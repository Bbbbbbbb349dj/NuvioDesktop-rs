//! Domain commands exposed to the Svelte UI: addons, catalogs, metadata, streams, library, search
//! history and settings.
//!
//! The heavy lifting lives in `nuvio-addons`, `nuvio-storage` and `nuvio-net`; this module only
//! wires them to Tauri, keeps the per-profile state and hands the UI JSON.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager as _;

use crate::auth::ActiveApi;
use nuvio_addons::{AddonClient, AddonRepository, CatalogPage, CatalogRequest};
use nuvio_core::addons::{AddonManifest, ManagedAddon};
use nuvio_core::home_catalog::HomeCatalogSettings;
use nuvio_core::library::LibraryItem;
use nuvio_core::meta::MetaDetails;
use nuvio_core::meta_screen::{self, MetaScreenSettings, MetaScreenSettingsChange};
use nuvio_core::player_settings::PlayerSettings;
use nuvio_core::poster::PosterCardStyle;
use nuvio_core::settings::NavBarStyle;
use nuvio_core::streams::StreamItem;
use nuvio_core::ui_text;
use nuvio_metadata::tmdb::{TmdbMetadataService, TmdbService};
use nuvio_net::{HttpClient, ImageCache, NetConfig};
use nuvio_storage::Database;
use nuvio_sync::membership::{
    MemberAccess, available_app_themes, resolve_app_theme, resolve_custom_theme_colors,
};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

/// Local data a cloud push follows (`AddonRepository`, `LibraryRepository`,
/// `HomeCatalogSettingsRepository` each push after their own changes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    Addons,
    Library,
    HomeCatalog,
    /// The profile settings blob (`ProfileSettingsSync`).
    ProfileSettings,
    /// Personal provider API keys (`ProviderCredentialSync`).
    ProviderCredentials,
    /// Media server connections/tokens (`MediaServerSync`).
    MediaServers,
    /// The profile's collections (`CollectionSyncService`).
    Collections,
}

type Notifier = Arc<dyn Fn(Change) + Send + Sync>;

/// Shared application state. Lives for the whole process; the player keeps its own state.
pub struct ApiState {
    /// Unique per installed account session (`Shell::install`), so app-wide caches keyed by the
    /// profile index can tell a new session on the same profile from the previous one.
    session: u64,
    notifier: Mutex<Option<Notifier>>,
    database: Arc<Database>,
    pub(crate) client: AddonClient,
    images: Arc<ImageCache>,
    http: HttpClient,
    /// `ProfileRepository.activeProfileId`, and the profile whose addons it reads
    /// (`AddonRepository.resolveEffectiveProfileId`).
    profile_id: AtomicI32,
    addon_profile_id: AtomicI32,
    /// One cancellation token per in-flight screen request (`request_id` from the UI).
    cancels: Mutex<HashMap<String, CancellationToken>>,
    /// `DominantColorState` cache: dominant colour per image URL (`None` = no usable swatch).
    dominant_colors: Mutex<HashMap<String, Option<u32>>>,
    /// `MetaDetailsRepository` peek cache for `ServerMatcher`.
    meta_cache: Mutex<HashMap<String, (MetaDetails, usize)>>,
    /// `CachedMetaEntry.metaScreenMeta`: the details page as last enriched (More Like This source
    /// applied) per `kind:id`, with the hash of the settings fingerprint it was built under.
    meta_screen_cache: Mutex<HashMap<String, (u64, MetaDetails, usize)>>,
    /// `TmdbService` / `TmdbMetadataService` and their caches.
    pub(crate) tmdb: Arc<TmdbMetadataService>,
    pub(crate) related: crate::related::Cache,
    /// `AddonRepository` runtime state (`isRefreshing`, `errorMessage`, `initialized`) for the
    /// addon profile. Never persisted, as upstream keeps it in `_uiState` only.
    addon_runtime: Mutex<AddonRuntime>,
    /// Serializes every read-compare-write of the stored Home layout (`crate::home_layout`), the
    /// cloud pull's included, as upstream changes one live repository copy.
    home_layout: Mutex<()>,
}

/// `ManagedAddon.isRefreshing`/`errorMessage`, `AddonRefreshJobs` and `initialized` of
/// `AddonRepository.kt` for one addon profile.
#[derive(Debug, Default)]
struct AddonRuntime {
    profile: i32,
    initialized: bool,
    next_job: u64,
    /// Manifest URL → the running refresh (`AddonRefreshJobs.active`).
    jobs: HashMap<String, u64>,
    /// Manifest URL → the last refresh failure.
    errors: HashMap<String, String>,
}

/// `addons-state` payload: the runtime state changed; `manifests` when a stored manifest did.
#[derive(Debug, Clone, Copy, Serialize)]
struct AddonsStateEvent {
    manifests: bool,
}

pub(crate) fn emit_addons_state(app: &tauri::AppHandle, manifests: bool) {
    use tauri::Emitter;
    let _ = app.emit("addons-state", AddonsStateEvent { manifests });
    // `AddonRepository.uiState` -> `retryMetadataResolutionWhenAddonMetaProvidersReady`.
    crate::watch_progress::on_addons_changed(app);
}

const META_CACHE_MAX_ENTRIES: usize = 256;
const META_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;

fn meta_cache_fits(bytes: usize) -> bool {
    bytes <= META_CACHE_MAX_BYTES
}

fn meta_cache_should_clear(entries: usize, total_bytes: usize, new_bytes: usize) -> bool {
    entries >= META_CACHE_MAX_ENTRIES || total_bytes.saturating_add(new_bytes) > META_CACHE_MAX_BYTES
}

impl ApiState {
    pub fn new(database: Arc<Database>, http: HttpClient, images: ImageCache) -> Self {
        static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            session: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            database,
            client: AddonClient::new(http.clone()),
            images: Arc::new(images),
            notifier: Mutex::new(None),
            profile_id: AtomicI32::new(1),
            addon_profile_id: AtomicI32::new(1),
            cancels: Mutex::new(HashMap::new()),
            dominant_colors: Mutex::new(HashMap::new()),
            meta_cache: Mutex::new(HashMap::new()),
            meta_screen_cache: Mutex::new(HashMap::new()),
            tmdb: Arc::new(TmdbMetadataService::new(TmdbService::new(http.clone()))),
            related: Default::default(),
            addon_runtime: Mutex::new(AddonRuntime {
                profile: 1,
                ..AddonRuntime::default()
            }),
            home_layout: Mutex::new(()),
            http,
        }
    }

    /// The Home layout lock (`crate::home_layout`). Never held across an `.await`.
    pub(crate) fn home_layout_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.home_layout
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The runtime state of `profile`; another profile's state is dropped first
    /// (`AddonRepository.onProfileChanged`).
    fn addon_runtime(&self, profile: i32) -> std::sync::MutexGuard<'_, AddonRuntime> {
        let mut runtime = self.addon_runtime.lock().expect("addon runtime");
        if runtime.profile != profile {
            *runtime = AddonRuntime {
                profile,
                next_job: runtime.next_job,
                ..AddonRuntime::default()
            };
        }
        runtime
    }

    /// `AddonRepository.uiState.addons`: the stored list with each addon's runtime state.
    pub(crate) fn addon_list(&self) -> Result<Vec<ManagedAddon>, nuvio_addons::AddonError> {
        let profile = self.addon_profile();
        let mut addons = AddonRepository::new(Arc::clone(&self.database), profile).load()?;
        let runtime = self.addon_runtime(profile);
        for addon in &mut addons {
            addon.is_refreshing = runtime.jobs.contains_key(&addon.manifest_url);
            addon.error_message = runtime.errors.get(&addon.manifest_url).cloned();
        }
        Ok(addons)
    }

    /// `AddonRefreshJobs.start` + `markRefreshing`: `None` while a refresh of that URL runs.
    pub(crate) fn begin_addon_refresh(&self, profile: i32, manifest_url: &str) -> Option<u64> {
        let mut runtime = self.addon_runtime(profile);
        if runtime.jobs.contains_key(manifest_url) {
            return None;
        }
        runtime.next_job += 1;
        let job = runtime.next_job;
        runtime.jobs.insert(manifest_url.to_string(), job);
        runtime.errors.remove(manifest_url);
        Some(job)
    }

    /// The end of `refreshAddon`: applied only while that job is still the current one.
    pub(crate) fn finish_addon_refresh(
        &self,
        profile: i32,
        manifest_url: &str,
        job: u64,
        error: Option<String>,
    ) -> bool {
        let mut runtime = self.addon_runtime.lock().expect("addon runtime");
        if runtime.profile != profile || runtime.jobs.get(manifest_url) != Some(&job) {
            return false;
        }
        runtime.jobs.remove(manifest_url);
        match error {
            Some(error) => runtime.errors.insert(manifest_url.to_string(), error),
            None => runtime.errors.remove(manifest_url),
        };
        true
    }

    /// Drops an addon's runtime state when it leaves the list or is installed again.
    fn forget_addon_runtime(&self, manifest_url: &str) {
        let mut runtime = self.addon_runtime(self.addon_profile());
        runtime.jobs.remove(manifest_url);
        runtime.errors.remove(manifest_url);
    }

    /// `AddonRepository.initialize`'s `initialized` flag: `true` the first time for this profile.
    pub(crate) fn mark_addons_initialized(&self) -> bool {
        let mut runtime = self.addon_runtime(self.addon_profile());
        !std::mem::replace(&mut runtime.initialized, true)
    }

    /// The account session this state belongs to (see `session`).
    pub(crate) fn session_id(&self) -> u64 {
        self.session
    }

    pub fn images(&self) -> Arc<ImageCache> {
        Arc::clone(&self.images)
    }

    /// Isolation/diagnostics only: entry counts and approximate bytes for Rust-side caches.
    pub(crate) fn memory_stats(&self) -> Vec<(&'static str, usize, usize)> {
        let mut stats = Vec::new();
        if let Ok(cache) = self.meta_cache.lock() {
            let entries = cache.len();
            let bytes = cache.iter().map(|(key, (_, size))| key.len() + 24 + size).sum();
            stats.push(("meta_cache", entries, bytes));
        }
        if let Ok(cache) = self.meta_screen_cache.lock() {
            let entries = cache.len();
            let bytes = cache
                .iter()
                .map(|(key, (_, _, size))| key.len() + 32 + size)
                .sum();
            stats.push(("meta_screen_cache", entries, bytes));
        }
        if let Ok(cache) = self.dominant_colors.lock() {
            let entries = cache.len();
            stats.push(("dominant_colors", entries, entries * 96));
        }
        let related = self.related.memory_stats();
        stats.push(("related", related.0, related.1));
        stats.extend(self.tmdb.memory_stats());
        if let Ok(cancels) = self.cancels.lock() {
            stats.push(("requests.in_flight", cancels.len(), cancels.len() * 64));
        }
        stats.extend(self.images.memory_stats());
        // The shell has no in-memory caches for these: addon manifests come from SQLite per
        // call and catalog/home rows live in the WebView UI. Report zeros so live diagnostics
        // make the absence explicit.
        stats.push(("addons.manifests_mem", 0, 0));
        stats.push(("catalog.responses_mem", 0, 0));
        stats
    }

    pub fn cancel_requests(&self) {
        for (_, token) in self.cancels.lock().expect("cancel registry").drain() {
            token.cancel();
        }
    }

    /// Called after each local change a registered account pushes.
    pub fn set_notifier(&self, notifier: Option<Notifier>) {
        *self.notifier.lock().expect("notifier") = notifier;
    }

    pub(crate) fn notify(&self, change: Change) {
        let notifier = self.notifier.lock().expect("notifier").clone();
        if let Some(notifier) = notifier {
            notifier(change);
        }
    }

    /// `isUsingPrimaryAddonsFromSecondaryProfile`: such a profile cannot change the list. The
    /// error is the i18n key `profile_primary_addons_required`, which the UI translates.
    fn ensure_own_addons(&self) -> Result<(), String> {
        if self.addon_profile() != self.profile() {
            return Err(PRIMARY_ADDONS_REQUIRED.into());
        }
        Ok(())
    }

    pub fn database(&self) -> &Arc<Database> {
        &self.database
    }

    pub fn addon_client(&self) -> &AddonClient {
        &self.client
    }

    pub fn profile(&self) -> i32 {
        self.profile_id.load(Ordering::Acquire)
    }

    pub fn addon_profile(&self) -> i32 {
        self.addon_profile_id.load(Ordering::Acquire)
    }

    /// Raw cached meta without the withUnreleasedFilter projection (`CachedMetaEntry.baseMeta`):
    /// what `MetaDetailsRepository.fetch` returns, and what the shuffle picker reads before it
    /// applies its own release rules.
    pub(crate) fn shuffle_cached_meta(&self, kind: &str, id: &str) -> Option<MetaDetails> {
        self.meta_cache
            .lock()
            .ok()?
            .get(&format!("{kind}:{id}"))
            .map(|(meta, _)| meta.clone())
    }

    pub(crate) fn cached_meta(&self, kind: &str, id: &str) -> Option<MetaDetails> {
        let meta = self
            .meta_cache
            .lock()
            .ok()?
            .get(&format!("{kind}:{id}"))
            .map(|(meta, _)| meta.clone())?;
        Some(self.with_unreleased_filter(meta))
    }

    /// `cachedEntry.metaScreenMeta?.takeIf { fingerprint matches }`, with `withUnreleasedFilter`.
    pub(crate) fn cached_meta_screen(&self, kind: &str, id: &str, fingerprint: u64) -> Option<MetaDetails> {
        let meta = self
            .meta_screen_cache
            .lock()
            .ok()?
            .get(&format!("{kind}:{id}"))
            .filter(|(stored, _, _)| *stored == fingerprint)
            .map(|(_, meta, _)| meta.clone())?;
        Some(self.with_unreleased_filter(meta))
    }

    pub(crate) fn cache_meta_screen(&self, kind: &str, id: &str, fingerprint: u64, meta: &MetaDetails) {
        let bytes = serde_json::to_vec(meta).map(|value| value.len()).unwrap_or(0);
        if !meta_cache_fits(bytes) {
            return;
        }
        if let Ok(mut cache) = self.meta_screen_cache.lock() {
            let total: usize = cache.values().map(|(_, _, size)| *size).sum();
            if meta_cache_should_clear(cache.len(), total, bytes) {
                cache.clear();
            }
            cache.insert(format!("{kind}:{id}"), (fingerprint, meta.clone(), bytes));
        }
    }

    /// `MetaDetails.withUnreleasedFilter`: with "Hide unreleased" on, More Like This and the
    /// collection keep only released titles, and an emptied rail loses its source.
    pub(crate) fn with_unreleased_filter(&self, mut meta: MetaDetails) -> MetaDetails {
        let settings = nuvio_core::home_catalog::HomeCatalogSettings::decode(
            self.get_setting("home_catalog_settings")
                .ok()
                .flatten()
                .as_deref(),
        );
        if settings.hide_unreleased_content {
            let today = nuvio_core::release_date::today_iso_date();
            let now = nuvio_core::release_date::now_epoch_ms();
            let released = |item: &nuvio_core::meta::MetaPreview| {
                !nuvio_core::release_date::is_unreleased(
                    item.raw_release_date.as_deref(),
                    item.release_info.as_deref(),
                    &today,
                    now,
                )
            };
            meta.more_like_this.retain(released);
            meta.collection_items.retain(released);
            if meta.more_like_this.is_empty() {
                meta.more_like_this_source = None;
            }
        }
        meta
    }

    pub(crate) fn cache_meta(&self, kind: &str, id: &str, meta: &MetaDetails) {
        let bytes = serde_json::to_vec(meta).map(|value| value.len()).unwrap_or(0);
        if !meta_cache_fits(bytes) {
            return;
        }
        if let Ok(mut cache) = self.meta_cache.lock() {
            let total: usize = cache.values().map(|(_, size)| *size).sum();
            if meta_cache_should_clear(cache.len(), total, bytes) {
                cache.clear();
            }
            cache.insert(format!("{kind}:{id}"), (meta.clone(), bytes));
        }
    }

    /// Points every data command at another profile and drops the previous profile's requests
    /// and per-screen state (`ProfileRepository.selectProfile` -> `onProfileChanged`).
    pub fn set_profile(&self, profile: i32, addon_profile: i32) {
        self.cancel_requests();
        // `StreamSearchSessions` keys searches by profile and drops other profiles' searches on
        // the next request; here they go at once.
        crate::stream_search::clear();
        // `AddonRepository.onProfileChanged`: a new addon profile starts uninitialized.
        drop(self.addon_runtime(addon_profile));
        self.addon_profile_id.store(addon_profile, Ordering::Release);
        self.profile_id.store(profile, Ordering::Release);
        self.clear_meta_caches();
    }

    /// `MetaDetailsRepository.clear()`: every meta this session holds, base and enriched page.
    pub(crate) fn clear_meta_caches(&self) {
        if let Ok(mut cache) = self.meta_cache.lock() {
            cache.clear();
        }
        if let Ok(mut cache) = self.meta_screen_cache.lock() {
            cache.clear();
        }
    }

    pub(crate) fn get_setting(&self, key: &str) -> Result<Option<String>, nuvio_storage::StorageError> {
        self.database
            .get_setting(&nuvio_storage::profile_setting_key(key, self.profile()))
    }

    pub(crate) fn remove_setting(&self, key: &str) -> Result<(), nuvio_storage::StorageError> {
        self.database
            .remove_setting(&nuvio_storage::profile_setting_key(key, self.profile()))
    }

    pub(crate) fn set_setting(&self, key: &str, value: &str) -> Result<(), nuvio_storage::StorageError> {
        self.database
            .set_setting(&nuvio_storage::profile_setting_key(key, self.profile()), value)
    }

    /// Raw global storage (the equivalent of a `DesktopStorage.store(...)` file store).
    pub(crate) fn store_get(&self, key: &str) -> Result<Option<String>, nuvio_storage::StorageError> {
        self.database.get_setting(key)
    }

    pub(crate) fn store_set(&self, key: &str, value: &str) -> Result<(), nuvio_storage::StorageError> {
        self.database.set_setting(key, value)
    }

    pub(crate) fn store_remove(&self, key: &str) -> Result<(), nuvio_storage::StorageError> {
        self.database.remove_setting(key)
    }

    pub(crate) fn repository(&self) -> AddonRepository {
        AddonRepository::new(
            Arc::clone(&self.database),
            self.addon_profile_id.load(Ordering::Acquire),
        )
    }

    /// Registers (and replaces) the token of a request, so switching screens cancels the old one.
    fn begin_request(&self, request_id: Option<&str>) -> CancellationToken {
        let token = CancellationToken::new();
        if let Some(request_id) = request_id.map(str::to_string).filter(|id| !id.is_empty()) {
            let mut cancels = self.cancels.lock().expect("cancel registry");
            if let Some(previous) = cancels.insert(request_id, token.clone()) {
                previous.cancel();
            }
        }
        token
    }

    fn end_request(&self, request_id: Option<&str>) {
        if let Some(request_id) = request_id.filter(|id| !id.is_empty()) {
            self.cancels.lock().expect("cancel registry").remove(request_id);
        }
    }

    /// `cancel_request`: stops the request registered under `request_id`, if it still runs.
    pub(crate) fn cancel_request(&self, request_id: &str) {
        if let Some(token) = self.cancels.lock().expect("cancel registry").remove(request_id) {
            token.cancel();
        }
    }

    /// Manifests of the enabled addons that declare `resource`.
    pub(crate) fn manifests_for(
        &self,
        resource: &str,
        kind: &str,
        id: &str,
    ) -> Result<Vec<nuvio_core::addons::AddonManifest>, String> {
        Ok(self
            .repository()
            .active_manifests()
            .map_err(error)?
            .into_iter()
            .filter(|manifest| manifest.supports_resource(resource, kind, id))
            .collect())
    }
}

fn error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------- addons

/// `AddonRepository.isUsingPrimaryAddonsFromSecondaryProfile` refusal, as an i18n key.
pub(crate) const PRIMARY_ADDONS_REQUIRED: &str = "profile_primary_addons_required";

#[tauri::command]
pub fn addon_list(state: ActiveApi) -> Result<Vec<ManagedAddon>, String> {
    state.addon_list().map_err(error)
}

/// `refreshAddon` with its runtime state: marks the addon refreshing, reloads the manifest and
/// keeps the failure on the addon. `Ok(None)` when a refresh of that URL is already running
/// (`AddonRefreshJobs.start` drops the second one); `Ok(Some(changed))` otherwise.
pub(crate) async fn refresh_addon_tracked(
    app: &tauri::AppHandle,
    api: &ApiState,
    manifest_url: &str,
    force_refresh: bool,
) -> Result<Option<bool>, String> {
    let profile = api.addon_profile();
    let Some(job) = api.begin_addon_refresh(profile, manifest_url) else {
        return Ok(None);
    };
    emit_addons_state(app, false);
    let repository = AddonRepository::new(Arc::clone(&api.database), profile);
    let before = repository.load().ok().and_then(|addons| {
        addons
            .into_iter()
            .find(|addon| addon.manifest_url == manifest_url)
            .and_then(|addon| addon.manifest)
    });
    let result = repository.reload(&api.client, manifest_url, force_refresh).await;
    let failure = result.as_ref().err().map(|failure| failure.to_string());
    let changed = matches!(&result, Ok(addon) if addon.manifest != before);
    if api.finish_addon_refresh(profile, manifest_url, job, failure.clone()) {
        emit_addons_state(app, false);
    }
    match failure {
        Some(failure) => Err(failure),
        None => Ok(Some(changed)),
    }
}

/// Refreshes the given addons together (one `refreshAddon` each) and announces each stored
/// manifest that changed as soon as it is in. `AddonRepository.refreshAddon` updates `uiState`
/// per addon, so Home and Search show an addon's catalogs when its manifest arrives; announcing
/// once after the slowest one left the first launch's Home empty until every manifest of the
/// pulled list had answered or timed out (TST-16).
pub(crate) async fn refresh_addons_tracked(
    app: &tauri::AppHandle,
    api: &ApiState,
    manifest_urls: Vec<String>,
    force_refresh: bool,
) {
    announce_each_changed(
        manifest_urls
            .iter()
            .map(|url| refresh_addon_tracked(app, api, url, force_refresh)),
        || emit_addons_state(app, true),
    )
    .await;
}

/// Runs `refreshes` together and calls `announce` once per changed manifest, as it lands.
pub(crate) async fn announce_each_changed<F>(
    refreshes: impl IntoIterator<Item = F>,
    mut announce: impl FnMut(),
) where
    F: std::future::Future<Output = Result<Option<bool>, String>>,
{
    use futures::StreamExt;
    let mut refreshes: futures::stream::FuturesUnordered<F> = refreshes.into_iter().collect();
    while let Some(result) = refreshes.next().await {
        if matches!(result, Ok(Some(true))) {
            announce();
        }
    }
}

/// `AddonRepository.initialize` (`AddonRepository.kt:73-102`, called when the app content
/// starts): once per addon profile, every enabled addon's manifest is fetched again in the
/// background. The stored manifest stays in use while the request runs.
#[tauri::command]
pub fn addon_initialize(app: tauri::AppHandle, state: ActiveApi) -> Result<(), String> {
    if !state.mark_addons_initialized() {
        return Ok(());
    }
    let urls: Vec<String> = state
        .repository()
        .load()
        .map_err(error)?
        .into_iter()
        .filter(|addon| addon.enabled)
        .map(|addon| addon.manifest_url)
        .collect();
    if urls.is_empty() {
        return Ok(());
    }
    let api = state.shared();
    tauri::async_runtime::spawn(async move {
        refresh_addons_tracked(&app, &api, urls, false).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn addon_install(
    app: tauri::AppHandle,
    state: ActiveApi,
    url: String,
    enabled: Option<bool>,
) -> Result<ManagedAddon, String> {
    state.ensure_own_addons()?;
    let installed = state
        .repository()
        .install(&state.client, &url, enabled.unwrap_or(true))
        .await
        .map_err(error)?;
    state.forget_addon_runtime(&installed.manifest_url);
    state.notify(Change::Addons);
    emit_addons_state(&app, true);
    Ok(installed)
}

/// The Refresh action (`refreshAddon(forceRefresh = true)`). The card follows the
/// `addons-state` events; the failure stays on the addon (`errorMessage`).
#[tauri::command]
pub async fn addon_refresh(
    app: tauri::AppHandle,
    state: ActiveApi,
    manifest_url: String,
) -> Result<(), String> {
    if let Ok(Some(true)) = refresh_addon_tracked(&app, &state, &manifest_url, true).await {
        emit_addons_state(&app, true);
    }
    Ok(())
}

/// `setAddonEnabled`: enabling an addon whose manifest never loaded refreshes it
/// (`AddonRepository.kt:291-314`).
#[tauri::command]
pub fn addon_set_enabled(
    app: tauri::AppHandle,
    state: ActiveApi,
    manifest_url: String,
    enabled: bool,
) -> Result<Vec<ManagedAddon>, String> {
    state.ensure_own_addons()?;
    let addons = state
        .repository()
        .set_enabled(&manifest_url, enabled)
        .map_err(error)?;
    state.notify(Change::Addons);
    emit_addons_state(&app, true);
    let needs_manifest = enabled
        && addons
            .iter()
            .any(|addon| addon.manifest_url == manifest_url && addon.manifest.is_none());
    if needs_manifest {
        let api = state.shared();
        tauri::async_runtime::spawn(async move {
            refresh_addons_tracked(&app, &api, vec![manifest_url], false).await;
        });
    }
    state.addon_list().map_err(error)
}

#[tauri::command]
pub fn addon_rename(
    app: tauri::AppHandle,
    state: ActiveApi,
    manifest_url: String,
    name: Option<String>,
) -> Result<Vec<ManagedAddon>, String> {
    state.ensure_own_addons()?;
    state
        .repository()
        .rename(&manifest_url, name.as_deref())
        .map_err(error)?;
    state.notify(Change::Addons);
    emit_addons_state(&app, true);
    state.addon_list().map_err(error)
}

#[tauri::command]
pub fn addon_remove(
    app: tauri::AppHandle,
    state: ActiveApi,
    manifest_url: String,
) -> Result<Vec<ManagedAddon>, String> {
    state.ensure_own_addons()?;
    state.repository().remove(&manifest_url).map_err(error)?;
    state.forget_addon_runtime(&manifest_url);
    state.notify(Change::Addons);
    emit_addons_state(&app, true);
    state.addon_list().map_err(error)
}

#[tauri::command]
pub fn addon_reorder(
    app: tauri::AppHandle,
    state: ActiveApi,
    manifest_urls: Vec<String>,
) -> Result<Vec<ManagedAddon>, String> {
    state.ensure_own_addons()?;
    state.repository().reorder(&manifest_urls).map_err(error)?;
    state.notify(Change::Addons);
    emit_addons_state(&app, true);
    state.addon_list().map_err(error)
}

// ---------------------------------------------------------------- catalog / meta / streams

/// `catalog_fetch` request: one catalog page with its optional extras.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFetchRequest {
    pub manifest_url: String,
    pub kind: String,
    pub catalog_id: String,
    pub genre: Option<String>,
    pub search: Option<String>,
    pub skip: Option<u32>,
    pub request_id: Option<String>,
}

#[tauri::command]
pub async fn catalog_fetch(state: ActiveApi, request: CatalogFetchRequest) -> Result<CatalogPage, String> {
    if let Some(connection_id) = request.manifest_url.strip_prefix("server:") {
        return match crate::servers_catalog::catalog_page(
            &state,
            connection_id,
            &request.catalog_id,
            request.skip.unwrap_or(0) as usize,
            crate::servers_catalog::SERVER_CATALOG_PAGE_SIZE,
        )
        .await
        {
            Ok(page) => Ok(page),
            Err(nuvio_engines::servers::ServerError::Cancelled) => {
                Err(crate::servers::CANCELLED_CODE.to_string())
            }
            Err(error) => Err(crate::servers::failure_code(error.failure()).to_string()),
        };
    }
    let repository = state.repository();
    let manifest = repository
        .load()
        .map_err(error)?
        .into_iter()
        .filter(ManagedAddon::is_active)
        .filter_map(|addon| addon.manifest)
        .find(|manifest| manifest.transport_url == request.manifest_url)
        .ok_or_else(|| format!("addon is not enabled: {}", request.manifest_url))?;
    let catalog = manifest
        .catalogs
        .iter()
        .find(|catalog| catalog.kind == request.kind && catalog.id == request.catalog_id)
        .ok_or_else(|| {
            format!(
                "catalog {}/{} is not in the manifest",
                request.kind, request.catalog_id
            )
        })?
        .clone();
    let token = state.begin_request(request.request_id.as_deref());
    let result = state
        .client
        .fetch_catalog(
            &manifest,
            &catalog,
            &CatalogRequest {
                genre: request.genre,
                search: request.search,
                skip: request.skip,
            },
            Some(&token),
        )
        .await;
    state.end_request(request.request_id.as_deref());
    result.map_err(error)
}

/// `FETCH_TIMEOUT_MS` / `TMDB_ENRICH_TIMEOUT_MS` of `MetaDetailsRepository`.
const FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(5_000);
const TMDB_ENRICH_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(5_000);

/// `resolveMetaLookupId`: a `tmdb:` id asks addons for its IMDb id when TMDB knows it.
async fn resolve_meta_lookup_id(state: &ApiState, kind: &str, id: &str, api_key: &str) -> String {
    let Some(tmdb_id) = nuvio_metadata::tmdb::tmdb_numeric_id(id) else {
        return id.to_owned();
    };
    tokio::time::timeout(
        FETCH_TIMEOUT,
        state.tmdb.ids().tmdb_to_imdb(api_key, tmdb_id, kind),
    )
    .await
    .ok()
    .flatten()
    .filter(|imdb_id| !imdb_id.trim().is_empty())
    .unwrap_or_else(|| id.to_owned())
}

/// `tryFetchMeta` after the addon answered: TMDB enrichment within 5 s, else the addon meta.
/// `TrackingSettingsRepository` is not ported, so its default More Like This source (Trakt)
/// applies and TMDB recommendations fill only an empty list.
async fn enrich_meta(state: &ApiState, meta: MetaDetails, fallback_item_id: &str) -> MetaDetails {
    let settings = crate::tmdb::load(state);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    let addon_meta = meta.clone();
    let prefer_tmdb = crate::tracking::load_settings(state).more_like_this_source
        == nuvio_trackers::tracking::MoreLikeThisSource::Tmdb;
    tokio::time::timeout(
        TMDB_ENRICH_TIMEOUT,
        state
            .tmdb
            .enrich_meta(meta, fallback_item_id, &settings, &api_key, prefer_tmdb),
    )
    .await
    .unwrap_or(addon_meta)
}

/// `TmdbMetadataService.fetchLocalizedBackdrop` for the landscape cards of the details poster
/// rails (`rememberDetailBackdrop`), in the profile's TMDB language.
#[tauri::command]
pub async fn tmdb_localized_backdrop(state: ActiveApi, id: String, kind: String) -> Option<String> {
    let settings = crate::tmdb::load(&state);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    state
        .tmdb
        .fetch_localized_backdrop(&api_key, &id, &kind, &settings.language)
        .await
}

/// `TmdbMetadataService.fetchPersonDetail` for the person page; `None` when TMDB is off or the
/// person cannot be loaded.
#[tauri::command]
pub async fn tmdb_person_detail(
    state: ActiveApi,
    person_id: i64,
    prefer_crew: bool,
) -> Option<nuvio_metadata::tmdb::metadata::PersonDetail> {
    let settings = crate::tmdb::load(&state);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    state
        .tmdb
        .fetch_person_detail(&settings, &api_key, person_id, Some(prefer_crew))
        .await
}

/// `TmdbMetadataService.fetchEntityBrowse` for the company / network page; `None` when TMDB is
/// off or nothing loads.
#[tauri::command]
pub async fn tmdb_entity_browse(
    state: ActiveApi,
    entity_kind: String,
    entity_id: i64,
    entity_name: String,
    source_type: String,
) -> Option<nuvio_metadata::tmdb::metadata::TmdbEntityBrowseData> {
    let settings = crate::tmdb::load(&state);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    state
        .tmdb
        .fetch_entity_browse(
            &settings,
            &api_key,
            nuvio_metadata::tmdb::metadata::TmdbEntityKind::from_route_value(&entity_kind),
            entity_id,
            &source_type,
            Some(&entity_name),
        )
        .await
}

/// `rememberOpenMeta`: a `tmdb:` poster opens under its IMDb id when TMDB knows it, otherwise
/// under the id it has.
#[tauri::command]
pub async fn meta_open_id(state: ActiveApi, id: String, kind: String) -> String {
    let Some(tmdb_id) = id
        .strip_prefix("tmdb:")
        .and_then(|value| value.parse::<i64>().ok())
    else {
        return id;
    };
    let settings = crate::tmdb::load(&state);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    state
        .tmdb
        .ids()
        .tmdb_to_imdb(&api_key, tmdb_id, &kind)
        .await
        .unwrap_or(id)
}

/// `tryFetchTmdbFallbackMeta`: the TMDB-only meta for a `tmdb:` id, within 5 s.
async fn tmdb_fallback_meta(state: &ApiState, kind: &str, id: &str) -> Option<MetaDetails> {
    let settings = crate::tmdb::load(state);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    tokio::time::timeout(
        TMDB_ENRICH_TIMEOUT,
        state.tmdb.fetch_standalone_meta(kind, id, &settings, &api_key),
    )
    .await
    .ok()
    .flatten()
}

/// `MetaDetailsRepository.fetch` without a request id: the meta this session already holds, else
/// the first enabled addon that answers within 5 s (TMDB enrichment included), else the TMDB-only
/// meta of a `tmdb:` id.
pub async fn fetch_meta(state: &ApiState, kind: &str, id: &str) -> Result<MetaDetails, String> {
    fetch_meta_inner(state, kind, id, true).await
}

/// `(metaUiState.meta ?: playerMeta)?.takeIf { it.id == parentMetaId }?.imdbId`: the IMDb id the
/// playing title's own meta names, for a title whose id is not one (`kitsu:`, `mal:`, `tmdb:`).
pub(crate) async fn playing_meta_imdb_id(
    state: &ApiState,
    kind: &str,
    parent_meta_id: &str,
) -> Option<String> {
    fetch_meta(state, kind, parent_meta_id)
        .await
        .ok()
        .filter(|meta| meta.id == parent_meta_id)
        .and_then(|meta| meta.imdb_id)
        .filter(|imdb_id| imdb_id.starts_with("tt"))
}

/// `resolveParentalGuideImdbId`: the title's or the video's IMDb id, else the meta's, else the one
/// TMDB knows for a `tmdb:` title (KEY-04).
pub(crate) async fn parental_guide_imdb_id(
    state: &ApiState,
    kind: &str,
    parent_meta_id: &str,
    video_id: &str,
) -> Option<String> {
    use nuvio_metadata::parental_guide::{extract_imdb_id, extract_tmdb_id};
    if let Some(imdb_id) = extract_imdb_id(parent_meta_id).or_else(|| extract_imdb_id(video_id)) {
        return Some(imdb_id);
    }
    if let Some(imdb_id) = playing_meta_imdb_id(state, kind, parent_meta_id).await {
        return Some(imdb_id);
    }
    let tmdb_id = extract_tmdb_id(parent_meta_id).or_else(|| extract_tmdb_id(video_id))?;
    let settings = crate::tmdb::load(state);
    let api_key = settings.effective_api_key(crate::tmdb::bundled_api_key());
    state.tmdb.ids().tmdb_to_imdb(api_key, tmdb_id, kind).await
}

/// `MetaDetailsRepository.fetch(..., cacheResult = false)`: the calendar's schedule fetch.
pub async fn fetch_meta_uncached(state: &ApiState, kind: &str, id: &str) -> Result<MetaDetails, String> {
    fetch_meta_inner(state, kind, id, false).await
}

async fn fetch_meta_inner(
    state: &ApiState,
    kind: &str,
    id: &str,
    cache: bool,
) -> Result<MetaDetails, String> {
    // `cachedMetaByRequestKey[requestKey]?.let { return it.baseMeta }` (TST-26): a held meta is
    // returned as it is, whether or not this caller caches what it fetches. Home's hero, hover
    // trailers, Continue Watching, the player and the resume prompt fetched every title again.
    if let Some(meta) = state.shuffle_cached_meta(kind, id) {
        log::debug!(target: "nuvio::meta", "meta cache hit for {kind} {id}");
        return Ok(meta);
    }
    log::debug!(target: "nuvio::meta", "meta cache miss for {kind} {id}");
    if nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(id)) {
        return match crate::servers_catalog::meta_details(state, id).await {
            Ok(meta) => {
                if cache {
                    state.cache_meta(kind, id, &meta);
                }
                Ok(meta)
            }
            Err(nuvio_engines::servers::ServerError::Cancelled) => Err(crate::servers::CANCELLED_CODE.into()),
            Err(error) => Err(crate::servers::failure_code(error.failure()).to_string()),
        };
    }
    let api_key = crate::tmdb::load(state)
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    let lookup_id = resolve_meta_lookup_id(state, kind, id, &api_key).await;
    let mut last_error = format!("no enabled addon provides metadata for {kind}/{lookup_id}");
    // `resolveMetaFromManifests`: a series without numbered episodes borrows the next addon's.
    let mut resolver = crate::meta_resolve::MetaResolver::new(kind);
    let mut resolved = None;
    for manifest in state.manifests_for("meta", kind, &lookup_id)? {
        let attempt = async {
            let meta = state.client.fetch_meta(&manifest, kind, &lookup_id, None).await?;
            Ok::<_, nuvio_addons::AddonError>(enrich_meta(state, meta, &lookup_id).await)
        };
        match tokio::time::timeout(FETCH_TIMEOUT, attempt).await {
            Ok(Ok(meta)) => {
                if let Some(meta) = resolver.offer(meta) {
                    resolved = Some(meta);
                    break;
                }
            }
            Ok(Err(failure)) => last_error = failure.to_string(),
            Err(_) => last_error = format!("meta from {} timed out", manifest.name),
        }
    }
    if let Some(meta) = resolved.or_else(|| resolver.finish()) {
        if cache {
            state.cache_meta(kind, id, &meta);
            if lookup_id != id {
                state.cache_meta(kind, &lookup_id, &meta);
            }
        }
        return Ok(meta);
    }
    match tmdb_fallback_meta(state, kind, id).await {
        Some(meta) => {
            if cache {
                state.cache_meta(kind, id, &meta);
            }
            Ok(meta)
        }
        None => Err(last_error),
    }
}

/// `MetaDetailsRepository.enrichForMetaScreen` → `applyMoreLikeThisSource`: the details page
/// shows the base meta from `meta_fetch` first, then asks for the More Like This rail of the
/// selected source (Trakt, Simkl or TMDB) here, as upstream enriches the published meta.
/// Media server titles keep their meta (`loadServerMeta` does not enrich).
///
/// The result is kept as the page's `metaScreenMeta`: opening the page again (Back from a cast,
/// company or related page) shows it at once while the settings fingerprint is unchanged, as
/// `MetaDetailsRepository.load` does (RDET-01).
#[tauri::command]
pub async fn meta_related(
    app: tauri::AppHandle,
    state: ActiveApi,
    kind: String,
    id: String,
    meta: MetaDetails,
) -> MetaDetails {
    if nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&id)) {
        return meta;
    }
    let shared = state.shared();
    let fingerprint = meta_screen_fingerprint(&app, &shared);
    if let Some(cached) = state.cached_meta_screen(&kind, &id, fingerprint) {
        return cached;
    }
    let profile = state.profile();
    let enriched = crate::related::apply(&state, meta, &kind, &id).await;
    if state.profile() == profile && meta_screen_fingerprint(&app, &shared) == fingerprint {
        state.cache_meta_screen(&kind, &id, fingerprint, &enriched);
    }
    state.with_unreleased_filter(enriched)
}

/// `buildMetaScreenSettingsFingerprint` (`MetaDetailsRepository.kt:546-560`): the MDBList
/// settings, the More Like This source with the Trakt connection, and the TMDB switches and
/// language, hashed.
fn meta_screen_fingerprint(app: &tauri::AppHandle, state: &Arc<ApiState>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mdblist = crate::mdblist_ratings::load(app, state);
    let tracking = crate::tracking::load_settings(state);
    let tmdb = crate::tmdb::load(state);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    mdblist.enabled.hash(&mut hasher);
    mdblist.api_key.trim().hash(&mut hasher);
    mdblist.enabled_providers_in_priority_order().hash(&mut hasher);
    format!("{:?}", (!mdblist.has_api_key()).then_some(&mdblist.account_scope)).hash(&mut hasher);
    format!("{:?}", tracking.more_like_this_source).hash(&mut hasher);
    crate::trakt::is_connected(state).hash(&mut hasher);
    tmdb.enabled.hash(&mut hasher);
    tmdb.use_more_like_this.hash(&mut hasher);
    tmdb.language.hash(&mut hasher);
    hasher.finish()
}

/// `details_no_addon_meta`: no enabled addon serves `meta` for the title (and TMDB has none).
pub(crate) const META_NO_ADDON_CODE: &str = "NO_ADDON_META";
/// `details_load_failed_all_addons`: every addon serving the title failed (and TMDB has none).
pub(crate) const META_ALL_ADDONS_FAILED_CODE: &str = "ALL_ADDONS_FAILED";

/// `MetaDetailsRepository.load`: the first enabled addon with a `meta` resource wins, enriched
/// from TMDB; a `tmdb:` id no addon answers falls back to the TMDB-only meta.
#[tauri::command]
pub async fn meta_fetch(
    app: tauri::AppHandle,
    state: ActiveApi,
    kind: String,
    id: String,
    request_id: Option<String>,
    for_details: Option<bool>,
) -> Result<MetaDetails, String> {
    let for_details = for_details.unwrap_or(false);
    if nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&id)) {
        let result = crate::servers_catalog::server_details(&state, &id).await;
        return match result {
            Ok(details) => {
                crate::servers_watched::apply_user_state_projection(
                    &state,
                    Some(&app),
                    state.profile(),
                    &details,
                );
                Ok(details.meta)
            }
            Err(nuvio_engines::servers::ServerError::Cancelled) => Err(crate::servers::CANCELLED_CODE.into()),
            Err(error) => Err(crate::servers::failure_code(error.failure()).to_string()),
        };
    }
    // `MetaDetailsRepository.load` / `peek`: a meta this session already loaded shows at once
    // (back from a cast, company or related page) instead of being fetched again.
    // The enriched page (`metaScreenMeta`) first when the settings did not change since (RDET-01).
    if for_details {
        let fingerprint = meta_screen_fingerprint(&app, &state.shared());
        if let Some(meta) = state
            .cached_meta_screen(&kind, &id, fingerprint)
            .or_else(|| state.cached_meta(&kind, &id))
        {
            return Ok(meta);
        }
    }
    let token = state.begin_request(request_id.as_deref());
    let api_key = crate::tmdb::load(&state)
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    let lookup_id = resolve_meta_lookup_id(&state, &kind, &id, &api_key).await;
    let manifests = match state.manifests_for("meta", &kind, &lookup_id) {
        Ok(manifests) => manifests,
        Err(failure) => {
            state.end_request(request_id.as_deref());
            return Err(failure);
        }
    };
    // `details_no_addon_meta` until an addon serving the title fails.
    let mut last_error = META_NO_ADDON_CODE.to_string();
    // `resolveMetaFromManifests`: a series without numbered episodes borrows the next addon's.
    let mut resolver = crate::meta_resolve::MetaResolver::new(&kind);
    let mut resolved = None;
    for manifest in manifests {
        match state
            .client
            .fetch_meta(&manifest, &kind, &lookup_id, Some(&token))
            .await
        {
            Ok(meta) => {
                let meta = enrich_meta(&state, meta, &lookup_id).await;
                if let Some(meta) = resolver.offer(meta) {
                    resolved = Some(meta);
                    break;
                }
            }
            Err(nuvio_addons::AddonError::Cancelled) => {
                state.end_request(request_id.as_deref());
                return Err("request cancelled".into());
            }
            Err(failure) => {
                log::debug!(
                    "meta from {} failed: {}",
                    manifest.name,
                    addon_failure_summary(&failure)
                );
                last_error = META_ALL_ADDONS_FAILED_CODE.to_string();
            }
        }
    }
    if let Some(meta) = resolved.or_else(|| resolver.finish()) {
        state.cache_meta(&kind, &id, &meta);
        if lookup_id != id {
            state.cache_meta(&kind, &lookup_id, &meta);
        }
        state.end_request(request_id.as_deref());
        return Ok(meta);
    }
    let fallback = tmdb_fallback_meta(&state, &kind, &id).await;
    if let Some(meta) = &fallback {
        state.cache_meta(&kind, &id, meta);
        if lookup_id != id {
            state.cache_meta(&kind, &lookup_id, meta);
        }
    }
    state.end_request(request_id.as_deref());
    fallback.ok_or(last_error)
}

/// `nuvio_stream_badge_settings` keys, shared with the `.properties` importer and the sync blob.
const STREAM_BADGE_RULES_KEY: &str = "stream_badge_rules";
const SHOW_FILE_SIZE_BADGES_KEY: &str = "show_file_size_badges";
const SHOW_ADDON_LOGO_KEY: &str = "show_addon_logo";
const SHOW_BADGES_IN_PLAYER_KEY: &str = "show_badges_in_player";
const PLAYER_BADGE_SOURCE_KEY: &str = "player_badge_source";
const STREAM_BACKGROUND_MODE_KEY: &str = "stream_background_mode";
const STREAM_BADGE_PLACEMENT_KEY: &str = "stream_badge_placement";
const LEGACY_DEBRID_STREAM_BADGE_RULES_KEY: &str = "debrid_stream_badge_rules";

fn bool_setting(state: &ApiState, key: &str, default: bool) -> bool {
    state
        .get_setting(key)
        .ok()
        .flatten()
        .map(|value| value.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(default)
}

/// `StreamBadgeSettingsRepository.loadFromDisk`: stored rules (with the legacy
/// `debrid_stream_badge_rules` migration) plus the display preferences.
pub(crate) fn load_stream_badge_settings(state: &ApiState) -> nuvio_core::badges::StreamBadgeSettings {
    let stored_rules = state
        .get_setting(STREAM_BADGE_RULES_KEY)
        .ok()
        .flatten()
        .as_deref()
        .and_then(nuvio_core::badges::parse_stream_badge_rules);
    let legacy_rules = if stored_rules.is_none() {
        state
            .get_setting(LEGACY_DEBRID_STREAM_BADGE_RULES_KEY)
            .ok()
            .flatten()
            .as_deref()
            .and_then(nuvio_core::badges::parse_stream_badge_rules)
    } else {
        None
    };
    let rules = stored_rules.or_else(|| legacy_rules.clone()).unwrap_or_default();
    if legacy_rules.is_some() && save_stream_badge_rules(state, &rules).is_ok() {
        let _ = state.remove_setting(LEGACY_DEBRID_STREAM_BADGE_RULES_KEY);
    }
    let defaults = nuvio_core::badges::StreamBadgeSettings::default();
    nuvio_core::badges::StreamBadgeSettings {
        rules,
        show_file_size_badges: bool_setting(state, SHOW_FILE_SIZE_BADGES_KEY, defaults.show_file_size_badges),
        show_addon_logo: bool_setting(state, SHOW_ADDON_LOGO_KEY, defaults.show_addon_logo),
        show_in_player: bool_setting(state, SHOW_BADGES_IN_PLAYER_KEY, defaults.show_in_player),
        player_badge_source: state
            .get_setting(PLAYER_BADGE_SOURCE_KEY)
            .ok()
            .flatten()
            .unwrap_or(defaults.player_badge_source),
        badge_placement: nuvio_core::badges::StreamBadgePlacement::parse_storage(
            state
                .get_setting(STREAM_BADGE_PLACEMENT_KEY)
                .ok()
                .flatten()
                .as_deref(),
        ),
        background_mode: nuvio_core::badges::StreamBackgroundMode::parse_storage(
            state
                .get_setting(STREAM_BACKGROUND_MODE_KEY)
                .ok()
                .flatten()
                .as_deref(),
        ),
    }
}

pub(crate) fn save_stream_badge_rules(
    state: &ApiState,
    rules: &nuvio_core::badges::StreamBadgeRules,
) -> Result<(), String> {
    let normalized = rules.normalized();
    let payload = if normalized.has_import() {
        serde_json::to_string(&normalized).map_err(error)?
    } else {
        String::new()
    };
    state.set_setting(STREAM_BADGE_RULES_KEY, &payload).map_err(error)
}

#[allow(dead_code)]
fn compiled_stream_badges(state: &ApiState) -> Vec<nuvio_core::badges::CompiledStreamBadgeFilter> {
    let rules = load_stream_badge_settings(state).rules;
    nuvio_core::badges::compile(&rules)
}

#[tauri::command]
pub async fn stream_badge_settings_get(state: ActiveApi) -> nuvio_core::badges::StreamBadgeSettings {
    load_stream_badge_settings(&state)
}

#[tauri::command]
pub async fn stream_badge_settings_set(
    state: ActiveApi,
    preferences: nuvio_core::badges::StreamBadgePreferences,
) -> Result<nuvio_core::badges::StreamBadgeSettings, String> {
    // Each upstream setter returns early when the value is unchanged and saves only its own key,
    // so a key that was never touched stays absent (and is not exported to the sync blob).
    let current = load_stream_badge_settings(&state);
    let set = |key: &str, value: &str| state.set_setting(key, value).map_err(error);
    let set_bool = |key: &str, value: bool| set(key, if value { "true" } else { "false" });
    let mut changed = false;
    if preferences.show_file_size_badges != current.show_file_size_badges {
        set_bool(SHOW_FILE_SIZE_BADGES_KEY, preferences.show_file_size_badges)?;
        changed = true;
    }
    if preferences.show_addon_logo != current.show_addon_logo {
        set_bool(SHOW_ADDON_LOGO_KEY, preferences.show_addon_logo)?;
        changed = true;
    }
    if preferences.show_in_player != current.show_in_player {
        set_bool(SHOW_BADGES_IN_PLAYER_KEY, preferences.show_in_player)?;
        changed = true;
    }
    if preferences.player_badge_source != current.player_badge_source {
        set(PLAYER_BADGE_SOURCE_KEY, &preferences.player_badge_source)?;
        changed = true;
    }
    if preferences.badge_placement != current.badge_placement {
        set(
            STREAM_BADGE_PLACEMENT_KEY,
            preferences.badge_placement.storage_value(),
        )?;
        changed = true;
    }
    if preferences.background_mode != current.background_mode {
        set(
            STREAM_BACKGROUND_MODE_KEY,
            preferences.background_mode.storage_value(),
        )?;
        changed = true;
    }
    if changed {
        state.notify(Change::ProfileSettings);
    }
    Ok(load_stream_badge_settings(&state))
}

/// `StreamBadgeSettingsRepository.importStreamBadgeRulesFromUrl`: downloads a Fusion-style badge
/// JSON, validates/parses it, upserts it by URL and activates it.
#[tauri::command]
pub async fn stream_badge_rules_import(
    state: ActiveApi,
    url: String,
) -> Result<nuvio_core::badges::StreamBadgeRules, String> {
    let normalized_url = url.trim().to_string();
    if normalized_url.is_empty() {
        return Err(ui_text::marker("settings_stream_badge_enter_url"));
    }
    let scheme = normalized_url.to_ascii_lowercase();
    if !scheme.starts_with("https://") && !scheme.starts_with("http://") {
        return Err(ui_text::marker("settings_stream_badge_url_scheme_invalid"));
    }
    let current = load_stream_badge_settings(&state).rules.normalized();
    let existing = current
        .imports
        .iter()
        .any(|import| import.source_url.eq_ignore_ascii_case(&normalized_url));
    if !existing && current.imports.len() >= nuvio_core::badges::STREAM_BADGE_IMPORT_LIMIT {
        return Err(ui_text::marker_with(
            "settings_stream_badge_import_limit",
            &[&nuvio_core::badges::STREAM_BADGE_IMPORT_LIMIT.to_string()],
        ));
    }
    let payload = state
        .http
        .get_text(&normalized_url, &[], false)
        .await
        .map_err(|failure| {
            let message = failure.to_string();
            if message.trim().is_empty() {
                ui_text::marker("settings_stream_badge_import_failed")
            } else {
                message
            }
        })?;
    let parsed =
        nuvio_core::badges::parse_stream_badge_import(&normalized_url, &payload).map_err(|message| {
            if message.trim().is_empty() {
                ui_text::marker("settings_stream_badge_import_failed")
            } else {
                message
            }
        })?;
    let next = current.upsert(parsed, true);
    save_stream_badge_rules(&state, &next)?;
    state.notify(Change::ProfileSettings);
    Ok(next)
}

#[tauri::command]
pub fn stream_badge_rules_set_active(
    state: ActiveApi,
    source_url: String,
) -> Result<nuvio_core::badges::StreamBadgeRules, String> {
    let current = load_stream_badge_settings(&state).rules.normalized();
    let next = current.set_active_source(&source_url);
    if next == current {
        return Ok(current);
    }
    save_stream_badge_rules(&state, &next)?;
    state.notify(Change::ProfileSettings);
    Ok(next)
}

#[tauri::command]
pub fn stream_badge_rules_delete(
    state: ActiveApi,
    source_url: String,
) -> Result<nuvio_core::badges::StreamBadgeRules, String> {
    let current = load_stream_badge_settings(&state).rules.normalized();
    let next = current.remove_source(&source_url);
    if next == current {
        return Ok(current);
    }
    save_stream_badge_rules(&state, &next)?;
    state.notify(Change::ProfileSettings);
    Ok(next)
}

/// `NetworkStatusRepository.probeCondition` without the Nuvio servers (this port has no account
/// backend): `Online` when either public probe answers within 4.5 s, otherwise `NoInternet`.
#[tauri::command]
pub async fn network_probe(_app: tauri::AppHandle) -> Result<&'static str, String> {
    const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(4_500);
    const PUBLIC_PROBE_PRIMARY: &str = "https://www.gstatic.com/generate_204";
    const PUBLIC_PROBE_FALLBACK: &str = "https://cloudflare.com/cdn-cgi/trace";
    let http = http_client(false).map_err(|error| error.to_string())?;
    let reachable = http.probe_reachable(PUBLIC_PROBE_PRIMARY, REQUEST_TIMEOUT).await
        || http.probe_reachable(PUBLIC_PROBE_FALLBACK, REQUEST_TIMEOUT).await;
    Ok(if reachable { "Online" } else { "NoInternet" })
}

/// Run both hero surfaces through the same kmpalette quantizer. The binary body is the
/// small RGBA sample, so the shell never has to decode a second copy of the full photo.
#[tauri::command]
pub async fn artwork_dominant_swatch(request: tauri::ipc::Request<'_>) -> Result<Option<u32>, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected RGBA artwork pixels".to_owned());
    };
    Ok(nuvio_core::palette::artwork_dominant_swatch(bytes))
}

/// The colours `MetaDetailsScreen` derives from a backdrop, as `#RRGGBBAA`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DominantBackdrop {
    /// `dominantBackdropBlendColor(dominant, background)`.
    backdrop: String,
    /// The dominant swatch itself (`extractedDominantColor`), which picks the scrollbar thumb.
    dominant: String,
}

/// The dominant colours of the image at `url`. `background` is the theme background (`#RRGGBB` or
/// `#RRGGBBAA`); when the image has no usable swatch both colours are the background, as
/// `DominantColorState` keeps its default colour.
#[tauri::command]
pub async fn image_dominant_backdrop_color(
    state: ActiveApi,
    url: String,
    background: String,
) -> Result<DominantBackdrop, String> {
    let background = parse_css_hex(&background).ok_or_else(|| format!("invalid colour {background}"))?;
    let cached = state
        .dominant_colors
        .lock()
        .expect("dominant colour cache")
        .get(&url)
        .copied();
    let dominant = match cached {
        Some(dominant) => dominant,
        None => {
            let image = state.images.get(&url).await.map_err(error)?;
            let dominant =
                tauri::async_runtime::spawn_blocking(move || nuvio_net::dominant_color_of(&image.bytes))
                    .await
                    .map_err(error)?;
            state
                .dominant_colors
                .lock()
                .expect("dominant colour cache")
                .insert(url, dominant);
            dominant
        }
    };
    let (backdrop, swatch) = match dominant {
        Some(dominant) => (
            nuvio_core::palette::dominant_backdrop_blend(dominant, background),
            dominant,
        ),
        None => (background, background),
    };
    Ok(DominantBackdrop {
        backdrop: css_hex(backdrop),
        dominant: css_hex(swatch),
    })
}

/// `0xAARRGGBB` as `#rrggbbaa`.
fn css_hex(color: u32) -> String {
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        (color >> 16) & 0xFF,
        (color >> 8) & 0xFF,
        color & 0xFF,
        color >> 24
    )
}

/// `#RRGGBB` / `#RRGGBBAA` as `0xAARRGGBB`.
fn parse_css_hex(value: &str) -> Option<u32> {
    let hex = value.trim().strip_prefix('#')?;
    let parsed = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(0xFF00_0000 | parsed),
        8 => Some((parsed & 0xFF) << 24 | parsed >> 8),
        _ => None,
    }
}

/// An addon the stream search asks, listed before its streams arrive.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamSource {
    pub addon_id: String,
    pub addon_name: String,
    pub addon_logo: Option<String>,
    /// `preferredGroupIds` of `orderAddonStreams`: preferred server sources come first.
    pub preferred: bool,
}

/// `StreamsRepository.load` targets: the compatible addons in the installed order, or why there are
/// none (`StreamsEmptyStateReason.NoAddonsInstalled` / `NoCompatibleAddons`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamSources {
    pub sources: Vec<StreamSource>,
    /// `installedAddonOrder`: the addons' names with built-in Usenet at its place among them
    /// (`BuiltInUsenetOrder.sourceOrder`); auto-play counts it as an installed addon.
    pub installed_order: Vec<String>,
    pub empty_reason: Option<&'static str>,
    /// `StreamsRepository.kt:161-182`: the streams of the meta video itself, shown as the only
    /// group (`addonId = "embedded"`) with no addon search and no auto-play.
    pub embedded: Option<EmbeddedStreamGroup>,
}

/// The `embedded` group of `StreamsRepository.load`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedStreamGroup {
    pub addon_name: String,
    pub streams: Vec<StreamItem>,
}

/// `streamAddonInstanceId`: `addon:<manifest id>:<manifest URL>`; the `addon:` prefix marks a
/// stream as an installed addon's (`StreamItem.isInstalledAddonStream`).
pub(crate) fn stream_addon_instance_id(manifest: &nuvio_core::addons::AddonManifest) -> String {
    format!("addon:{}:{}", manifest.id, manifest.transport_url)
}

#[tauri::command]
pub fn streams_sources(
    state: ActiveApi,
    kind: String,
    id: String,
    season: Option<i32>,
    episode: Option<i32>,
    parent_meta_id: Option<String>,
) -> Result<StreamSources, String> {
    cancel_stream_badges(&kind, &id, season, episode);
    // `MetaDetailsRepository.findEmbeddedStreams(videoId)` over the title's meta, before any addon.
    let embedded = parent_meta_id
        .as_deref()
        .and_then(|parent| state.cached_meta(&kind, parent))
        .map(|meta| find_embedded_streams(&meta, &id))
        .unwrap_or_default();
    if let Some(first) = embedded.first() {
        // `StreamBadgePresentation.apply(listOf(group), rules)`.
        let mut badges = nuvio_core::badges::StreamBadgeCache::new(load_stream_badge_settings(&state).rules);
        let addon_name = first.addon_name.clone();
        let streams = embedded
            .into_iter()
            .map(|stream| {
                let matched = badges.match_and_cache(&stream);
                nuvio_core::badges::with_badges(stream, &matched)
            })
            .collect();
        return Ok(StreamSources {
            sources: Vec::new(),
            installed_order: Vec::new(),
            empty_reason: None,
            embedded: Some(EmbeddedStreamGroup { addon_name, streams }),
        });
    }
    // `isNativeServerRequest`: only the server group is queried, never addons.
    let is_native_server = nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&id));
    let installed_addons = if is_native_server {
        Vec::new()
    } else {
        state.repository().active_addons().map_err(error)?
    };
    let no_addons = installed_addons.is_empty();
    // `InstalledStreamAddonTarget`: compatible addons by display name, in installation order.
    let compatible: Vec<(String, String, nuvio_core::addons::AddonManifest)> = installed_addons
        .into_iter()
        .filter_map(|addon| {
            let manifest = addon.manifest.clone()?;
            if !manifest.supports_resource("stream", &kind, &id) {
                return None;
            }
            Some((addon.display_title(), addon.manifest_url, manifest))
        })
        .collect();
    // Built-in sources are searched on play, so a title can play even with no addon installed.
    let usenet = if is_native_server {
        None
    } else {
        crate::usenet::stream_target(&state, &kind, &id, season, episode, parent_meta_id.as_deref())
    };
    // `BuiltInUsenetOrder.sourceOrder(addonNames = streamAddons.map { it.addonName },
    // addonUrls = streamAddons.map { it.manifestUrl }, ...)`.
    let installed_order = nuvio_engines::usenet::order::source_order(
        &compatible
            .iter()
            .map(|(name, _, _)| name.clone())
            .collect::<Vec<_>>(),
        &compatible
            .iter()
            .map(|(_, url, _)| url.clone())
            .collect::<Vec<_>>(),
        usenet
            .as_ref()
            .map(|_| nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_NAME),
        usenet
            .as_ref()
            .and_then(|target| target.config.addons_above.as_deref()),
    );
    let addon_sources: Vec<StreamSource> = compatible
        .into_iter()
        .map(|(addon_name, _, manifest)| StreamSource {
            addon_id: stream_addon_instance_id(&manifest),
            addon_name,
            addon_logo: manifest.logo_url,
            preferred: false,
        })
        .collect();
    let server_sources = crate::servers_streams::server_sources(&state.shared(), &kind, &id, season, episode);
    let (preferred_servers, other_servers): (Vec<_>, Vec<_>) =
        server_sources.into_iter().partition(|source| source.preferred);
    let mut sources: Vec<StreamSource> = preferred_servers
        .into_iter()
        .map(|source| StreamSource {
            addon_id: source.addon_id,
            addon_name: source.addon_name,
            addon_logo: None,
            preferred: true,
        })
        .collect();
    sources.extend(addon_sources);
    sources.extend(other_servers.into_iter().map(|source| StreamSource {
        addon_id: source.addon_id,
        addon_name: source.addon_name,
        addon_logo: None,
        preferred: false,
    }));
    if usenet.is_some() {
        sources.push(StreamSource {
            addon_id: nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_ID.to_owned(),
            addon_name: nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_NAME.to_owned(),
            addon_logo: None,
            preferred: false,
        });
    }
    let empty_reason = sources.is_empty().then_some(if no_addons {
        "NoAddonsInstalled"
    } else {
        "NoCompatibleAddons"
    });
    Ok(StreamSources {
        sources,
        installed_order,
        empty_reason,
        embedded: None,
    })
}

/// `AppFeaturePolicy.desktop.kt`, exposed for audit/tooling; UI gates read the mirrored TS module.
#[tauri::command]
pub fn app_feature_policy_get() -> nuvio_core::app_feature_policy::AppFeaturePolicy {
    nuvio_core::app_feature_policy::DESKTOP
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackAvailability {
    pub can_stream: bool,
    pub can_play: bool,
}

/// `MetaDetailsRepository.findEmbeddedStreams(videoId).isNotEmpty()`.
pub(crate) fn embedded_streams_available(meta: &nuvio_core::meta::MetaDetails, video_id: &str) -> bool {
    !find_embedded_streams(meta, video_id).is_empty()
}

/// `MetaDetailsRepository.findEmbeddedStreams(videoId)` (`MetaDetailsRepository.kt:630-660`): the
/// streams of the meta video `video_id` names, by id, then season/episode, then id prefix, then
/// every video's streams when `video_id` is the title itself.
pub(crate) fn find_embedded_streams(meta: &nuvio_core::meta::MetaDetails, video_id: &str) -> Vec<StreamItem> {
    let videos_with_streams: Vec<&nuvio_core::meta::MetaVideo> = meta
        .videos
        .iter()
        .filter(|video| !video.streams.is_empty())
        .collect();
    if videos_with_streams.is_empty() {
        return Vec::new();
    }
    if let Some(video) = videos_with_streams.iter().find(|video| video.id == video_id) {
        return video.streams.clone();
    }
    let parts: Vec<&str> = video_id.split(':').collect();
    if parts.len() >= 3 {
        let season = parts[parts.len() - 2].parse::<i32>().ok();
        let episode = parts[parts.len() - 1].parse::<i32>().ok();
        if let (Some(season), Some(episode)) = (season, episode)
            && let Some(video) = videos_with_streams
                .iter()
                .find(|video| video.season == Some(season) && video.episode == Some(episode))
        {
            return video.streams.clone();
        }
    }
    if let Some(video) = videos_with_streams
        .iter()
        .find(|video| video.id.starts_with(&format!("{video_id}:")))
    {
        return video.streams.clone();
    }
    if video_id == meta.id {
        return videos_with_streams
            .iter()
            .flat_map(|video| video.streams.iter().cloned())
            .collect();
    }
    Vec::new()
}

/// `ServerStreams.canServe(type, videoId)`: native refs need an enabled connection; catalog
/// titles need an enabled connection whose selected libraries the matcher can support.
pub(crate) fn server_can_serve(api: &std::sync::Arc<ApiState>, kind: &str, video_id: &str) -> bool {
    if let Some(reference) = nuvio_engines::servers::models::ServerItemRef::parse(Some(video_id)) {
        return crate::servers::connection(api, &reference.connection_id)
            .is_some_and(|connection| connection.enabled);
    }
    !crate::servers_streams::server_sources(api, kind, video_id, None, None).is_empty()
}

/// `PlaybackAvailability.canPlay` / `canStream` for Details and Shuffle.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn playback_availability(
    app: tauri::AppHandle,
    api: ActiveApi,
    content_type: String,
    video_id: String,
    parent_meta_id: String,
    parent_meta_type: String,
    season_number: Option<i32>,
    episode_number: Option<i32>,
) -> Result<PlaybackAvailability, String> {
    let shared = api.shared();
    let addons = shared
        .manifests_for("stream", &content_type, &video_id)
        .map(|manifests| !manifests.is_empty())
        .unwrap_or(false);
    let embedded = shared
        .cached_meta(&parent_meta_type, &parent_meta_id)
        .is_some_and(|meta| embedded_streams_available(&meta, &video_id));
    let servers = server_can_serve(&shared, &content_type, &video_id);
    let plugins = if !nuvio_core::app_feature_policy::DESKTOP.plugins_enabled || addons || embedded || servers
    {
        false
    } else {
        !crate::plugins::runtime_plugin_groups(&app, &shared, &content_type)
            .await
            .is_empty()
    };
    // Built-in sources are searched on play, so a title can play even with no addon installed
    // (`UsenetStreamSource.create(type, videoId, season = null, episode = null) != null`).
    let usenet = crate::usenet::stream_source_available(&shared, &content_type, &video_id);
    let can_stream = addons || plugins || embedded || servers || usenet;
    let can_play = can_stream
        || crate::downloads::find_playable_download(
            &app,
            &api,
            &parent_meta_id,
            season_number,
            episode_number,
            Some(&video_id),
        )
        .is_some();
    Ok(PlaybackAvailability { can_stream, can_play })
}

/// What the Streams screen hears from its source search: one addon or server group, or one
/// plugin scraper's streams, each already through `presentStreamGroup`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StreamSearchEvent {
    #[serde(rename_all = "camelCase")]
    Addon {
        addon_id: String,
        streams: Vec<StreamItem>,
        /// The addon's error text, or a server failure code (`serverFailureText`).
        error: Option<String>,
        /// Built-in Usenet keeps loading until every indexer answered.
        loading: bool,
    },
    #[serde(rename_all = "camelCase")]
    Plugin {
        addon_id: String,
        streams: Vec<StreamItem>,
        error: Option<String>,
    },
    /// Sent last, after every result above, so the screen settles in order.
    Done,
}

/// `StreamsRepository.load` → `StreamSearchSessions.search`: joins (or starts) the shared search
/// of this title and episode and sends each result as it arrives, the ones already in first. A
/// cancelled request only stops listening; the search carries on for the other screens.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn streams_search(
    app: tauri::AppHandle,
    state: ActiveApi,
    debrid: tauri::State<'_, crate::debrid::DebridShell>,
    kind: String,
    id: String,
    season: Option<i32>,
    episode: Option<i32>,
    request_id: Option<String>,
    force_refresh: Option<bool>,
    parent_meta_id: Option<String>,
    on_event: tauri::ipc::Channel<StreamSearchEvent>,
) -> Result<(), String> {
    use crate::stream_search::LOG;
    let started = std::time::Instant::now();
    log::info!(target: LOG, "streams screen asks for {kind} {id} (season {season:?}, episode {episode:?})");
    let api = state.shared();
    let targets = crate::stream_search::build_targets(
        &app,
        &api,
        &kind,
        &id,
        season,
        episode,
        parent_meta_id.as_deref(),
    );
    let Some((token, targets)) = begin_stream_search(&api, request_id.as_deref(), targets).await else {
        log::info!(
            target: LOG,
            "streams screen for {kind} {id}: nothing to search, done after {} ms",
            started.elapsed().as_millis()
        );
        let _ = on_event.send(StreamSearchEvent::Done);
        return Ok(());
    };
    // Only for a search that goes ahead: `streams_badges_cancel` may already have dropped the
    // handle of a panel that closed while the targets were built.
    let presentation = StreamPresentation::start(&api, |rules| {
        deferred_badges_handle(&app, &kind, &id, season, episode, rules)
    });
    let subscription =
        crate::stream_search::search(&api, debrid.apis(), targets, force_refresh.unwrap_or(false));
    forward_stream_search(
        &api,
        subscription,
        &token,
        &presentation,
        &kind,
        &id,
        started,
        |event| on_event.send(event).is_ok(),
    )
    .await;
    end_stream_search(&api, request_id.as_deref(), &token);
    log::info!(
        target: LOG,
        "streams screen for {kind} {id}: {} after {} ms",
        if token.is_cancelled() { "stopped listening" } else { "done" },
        started.elapsed().as_millis()
    );
    let _ = on_event.send(StreamSearchEvent::Done);
    Ok(())
}

/// What the Streams screen presents each result with (`presentStreamGroup`): the badge rules of
/// this title and the debrid settings, read once when the search starts.
pub(crate) struct StreamPresentation {
    pub badges: std::sync::Arc<nuvio_core::badges::DeferredStreamBadges>,
    pub debrid_settings: nuvio_engines::debrid::settings::DebridSettings,
}

impl StreamPresentation {
    /// Reads the settings and makes the badge handle with `badges`. Nothing here waits for the
    /// badge rules to compile (TST-30): they compile on a thread of their own.
    pub(crate) fn start(
        state: &ApiState,
        badges: impl FnOnce(
            &nuvio_core::badges::StreamBadgeRules,
        ) -> std::sync::Arc<nuvio_core::badges::DeferredStreamBadges>,
    ) -> Self {
        let rules = load_stream_badge_settings(state).rules;
        Self {
            badges: badges(&rules),
            debrid_settings: crate::debrid::load_settings(state),
        }
    }

    /// `presentStreamGroup` for one result.
    fn present(
        &self,
        api: &ApiState,
        completion: &crate::stream_search::StreamLoadCompletion,
    ) -> StreamSearchEvent {
        use crate::stream_search::{SourceFailure, StreamLoadCompletion};
        match completion {
            StreamLoadCompletion::Addon {
                addon_id,
                streams,
                error,
                loading,
            } => StreamSearchEvent::Addon {
                addon_id: addon_id.clone(),
                // Results held from earlier predate releases tried since: label and arrange them again.
                // Built-in releases reach the webview without credentials (RUS-04).
                streams: crate::usenet::releases_for_webview(
                    api,
                    crate::stream_search::present_streams(
                        crate::usenet::arrange_outcomes(addon_id, streams.clone()),
                        &self.badges,
                        &self.debrid_settings,
                    ),
                ),
                loading: *loading,
                error: error.as_ref().map(|error| match error {
                    SourceFailure::Message(message) => message.clone(),
                    SourceFailure::Server(failure) => crate::servers::failure_code(*failure).to_string(),
                }),
            },
            StreamLoadCompletion::PluginScraper {
                addon_id,
                streams,
                error,
            } => StreamSearchEvent::Plugin {
                addon_id: addon_id.clone(),
                streams: crate::stream_search::present_streams(
                    streams.clone(),
                    &self.badges,
                    &self.debrid_settings,
                ),
                error: error.clone(),
            },
        }
    }
}

/// A wait at least this long is named in the timing log.
const LOGGED_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// The listening half of `StreamsRepository.load`: each result of the search, as it arrives,
/// through `presentStreamGroup` and then to `send`. Returns when the search ends, `token` is
/// cancelled or `send` refuses. A result that did not go out at once says in the log what held
/// it: earlier results still being presented, or the badge rules still compiling (TST-30).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn forward_stream_search(
    api: &ApiState,
    mut subscription: crate::stream_search::StreamSearchSubscription,
    token: &CancellationToken,
    presentation: &StreamPresentation,
    kind: &str,
    id: &str,
    started: std::time::Instant,
    mut send: impl FnMut(StreamSearchEvent) -> bool,
) {
    use crate::stream_search::LOG;
    loop {
        let next = tokio::select! {
            _ = token.cancelled() => None,
            next = subscription.next_with_wait() => next,
        };
        let Some((completion, queued)) = next else { break };
        let presenting = std::time::Instant::now();
        let event = presentation.present(api, &completion);
        let presented = presenting.elapsed();
        let (group, count, loading) = match &event {
            StreamSearchEvent::Addon {
                addon_id,
                streams,
                loading,
                ..
            } => (addon_id.as_str(), streams.len(), *loading),
            StreamSearchEvent::Plugin {
                addon_id, streams, ..
            } => (addon_id.as_str(), streams.len(), false),
            StreamSearchEvent::Done => ("", 0, false),
        };
        let mut waits = Vec::new();
        if let Some(queued) = queued.filter(|queued| *queued >= LOGGED_WAIT) {
            waits.push(format!("waited {} ms behind earlier results", queued.as_millis()));
        }
        let compiling = presentation.badges.take_compile_wait();
        if compiling >= LOGGED_WAIT {
            waits.push(format!(
                "waited {} ms for the badge rules to compile",
                compiling.as_millis()
            ));
        }
        let group = log_group_label(group);
        log::info!(
            target: LOG,
            "streams screen for {kind} {id}: {group} sent with {count} streams{} at {} ms (presented in {} ms){}",
            if loading { ", still loading" } else { "" },
            started.elapsed().as_millis(),
            presented.as_millis(),
            if waits.is_empty() { String::new() } else { format!("; {}", waits.join(", ")) }
        );
        if !send(event) {
            break;
        }
    }
}

/// A group id for the timing log without the URL it may carry: installed addons are
/// `addon:<manifest id>:<manifest URL>` and plugin groups name their repository URL.
fn log_group_label(group_id: &str) -> String {
    if let Some(rest) = group_id.strip_prefix("addon:") {
        return format!("addon {}", rest.split(':').next().unwrap_or_default());
    }
    match group_id.split_once(':') {
        Some((kind, rest)) if rest.contains("://") => format!("{kind} group"),
        _ => group_id.to_owned(),
    }
}

/// Start of `streams_search` (R11-01): the cancel token is registered before the targets are
/// built, because `build_targets` waits for the profile state and the plugins lock, and a
/// `cancel_request` sent meanwhile (the panel closed or reloaded at once) must not be lost.
/// `None` when the request was cancelled meanwhile or there is nothing to search: no search starts
/// and the caller only sends `Done`.
pub(crate) async fn begin_stream_search(
    state: &ApiState,
    request_id: Option<&str>,
    targets: impl std::future::Future<Output = crate::stream_search::StreamSearchTargets>,
) -> Option<(CancellationToken, crate::stream_search::StreamSearchTargets)> {
    let token = state.begin_request(request_id);
    let targets = targets.await;
    if token.is_cancelled() || targets.is_empty() {
        end_stream_search(state, request_id, &token);
        return None;
    }
    Some((token, targets))
}

/// Releases the request's cancel token. A cancelled token is no longer registered:
/// `cancel_request` removed it, or a newer request with the same id (a reload of the Streams
/// panel) replaced it, and removing the entry would then drop that newer request's token.
fn end_stream_search(state: &ApiState, request_id: Option<&str>, token: &CancellationToken) {
    if !token.is_cancelled() {
        state.end_request(request_id);
    }
}

/// Log-safe summary of an add-on failure: kind/status only, never a URL or token.
pub(crate) fn addon_failure_summary(failure: &nuvio_addons::AddonError) -> String {
    use nuvio_addons::AddonError;
    match failure {
        AddonError::Net(nuvio_net::NetError::Status { status, .. }) => format!("HTTP {status}"),
        AddonError::Net(nuvio_net::NetError::Timeout(_)) => "timeout".to_string(),
        AddonError::Net(nuvio_net::NetError::TooLarge(_)) => "response too large".to_string(),
        AddonError::Net(nuvio_net::NetError::InvalidUrl(_)) => "invalid URL".to_string(),
        AddonError::Net(nuvio_net::NetError::Request(_)) => "network error".to_string(),
        AddonError::Url(_) => "invalid manifest URL".to_string(),
        AddonError::Storage(_) => "storage error".to_string(),
        AddonError::NotFound(_) => "addon not installed".to_string(),
        AddonError::AlreadyInstalled => "addon already installed".to_string(),
        AddonError::Json(_) => "invalid JSON".to_string(),
        AddonError::Manifest(_) => "invalid manifest".to_string(),
        AddonError::Catalog(_) => "invalid catalog".to_string(),
        AddonError::Meta(_) => "invalid meta".to_string(),
        AddonError::Streams(_) => "invalid streams".to_string(),
        AddonError::Cancelled => "request cancelled".to_string(),
    }
}

/// `StreamBadgePresentation.apply`: keeps the addon badges and appends the matched rules.
pub const EVENT_STREAM_BADGES: &str = "stream-badges-matched";
static STREAM_BADGES_PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_stream_badge_matching_paused(paused: bool) {
    STREAM_BADGES_PAUSED.store(paused, std::sync::atomic::Ordering::SeqCst);
    let handles: Vec<std::sync::Arc<nuvio_core::badges::DeferredStreamBadges>> = deferred_badges_handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .map(|(_, handle)| handle.clone())
        .collect();
    for handle in handles {
        if paused {
            handle.pause();
        } else {
            handle.resume();
        }
    }
}

fn deferred_badges_handles() -> &'static std::sync::Mutex<
    std::collections::HashMap<
        String,
        (
            nuvio_core::badges::StreamBadgeRules,
            std::sync::Arc<nuvio_core::badges::DeferredStreamBadges>,
        ),
    >,
> {
    #[allow(clippy::type_complexity)]
    static HANDLES: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<
                String,
                (
                    nuvio_core::badges::StreamBadgeRules,
                    std::sync::Arc<nuvio_core::badges::DeferredStreamBadges>,
                ),
            >,
        >,
    > = std::sync::OnceLock::new();
    HANDLES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn stream_badges_key(kind: &str, id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    format!(
        "{kind}|{id}|{}|{}",
        season.map_or("n".into(), |v| v.to_string()),
        episode.map_or("n".into(), |v| v.to_string())
    )
}

fn cancel_stream_badges(kind: &str, id: &str, season: Option<i32>, episode: Option<i32>) {
    let key = stream_badges_key(kind, id, season, episode);
    if let Some((_, handle)) = deferred_badges_handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key)
    {
        handle.cancel();
    }
}

#[tauri::command]
pub fn streams_badges_cancel(kind: String, id: String, season: Option<i32>, episode: Option<i32>) {
    cancel_stream_badges(&kind, &id, season, episode);
}

pub(crate) fn cancel_player_stream_badges() {
    cancel_player_stream_badges_panel("");
}

pub(crate) fn cancel_player_stream_badges_panel(panel: &str) {
    let prefix = if panel.is_empty() {
        "player|".to_string()
    } else {
        format!("player|{panel}|")
    };
    let removed: Vec<_> = {
        let mut handles = deferred_badges_handles()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let keys: Vec<String> = handles
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|key| handles.remove(&key).map(|(_, handle)| handle))
            .collect()
    };
    for handle in removed {
        handle.cancel();
    }
}

pub(crate) fn resume_player_stream_badges(panel: &str) {
    let prefix = format!("player|{panel}|");
    let handles: Vec<_> = deferred_badges_handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(_, (_, handle))| handle.clone())
        .collect();
    for handle in handles {
        handle.resume();
    }
}

pub(crate) fn new_player_stream_badges(
    app: &tauri::AppHandle,
    panel: &str,
    kind: &str,
    id: &str,
    rules: &nuvio_core::badges::StreamBadgeRules,
    replace: bool,
) -> std::sync::Arc<nuvio_core::badges::DeferredStreamBadges> {
    if replace {
        cancel_player_stream_badges_panel(panel);
    }
    let key = format!("player|{panel}|{kind}|{id}");
    let mut handles = deferred_badges_handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((existing_rules, handle)) = handles.get(&key)
        && existing_rules == rules
    {
        handle.resume();
        return handle.clone();
    }
    if let Some((_, old)) = handles.remove(&key) {
        old.cancel();
    }
    let app = app.clone();
    let callback: nuvio_core::badges::BadgesMatchedCallback = std::sync::Arc::new(move |matched| {
        let host = app.state::<crate::player_host::PlayerHost>();
        host.merge_stream_badges(&app, matched);
    });
    let handle = std::sync::Arc::new(nuvio_core::badges::DeferredStreamBadges::new(
        rules.clone(),
        None,
        callback,
    ));
    handles.insert(key, (rules.clone(), handle.clone()));
    handle
}

fn deferred_badges_handle(
    app: &tauri::AppHandle,
    kind: &str,
    id: &str,
    season: Option<i32>,
    episode: Option<i32>,
    rules: &nuvio_core::badges::StreamBadgeRules,
) -> std::sync::Arc<nuvio_core::badges::DeferredStreamBadges> {
    let key = stream_badges_key(kind, id, season, episode);
    let mut handles = deferred_badges_handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((existing_rules, handle)) = handles.get(&key)
        && existing_rules == rules
    {
        return handle.clone();
    }
    if let Some((_, old)) = handles.remove(&key) {
        old.cancel();
    }
    #[derive(Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Payload {
        kind: String,
        id: String,
        season: Option<i32>,
        episode: Option<i32>,
        matched: std::collections::BTreeMap<String, Vec<nuvio_core::badges::StreamBadge>>,
    }
    let app = app.clone();
    let kind_owned = kind.to_string();
    let id_owned = id.to_string();
    let callback: nuvio_core::badges::BadgesMatchedCallback = std::sync::Arc::new(move |matched| {
        let payload = Payload {
            kind: kind_owned.clone(),
            id: id_owned.clone(),
            season,
            episode,
            matched: matched
                .iter()
                .map(|(key, badges)| (key.clone(), badges.clone()))
                .collect(),
        };
        let _ = tauri::Emitter::emit(&app, EVENT_STREAM_BADGES, payload);
    });
    let handle = std::sync::Arc::new(nuvio_core::badges::DeferredStreamBadges::new(
        rules.clone(),
        None,
        callback,
    ));
    handles.insert(key, (rules.clone(), handle.clone()));
    handle
}

#[allow(dead_code)]
fn stream_badge_cache() -> &'static std::sync::Mutex<Option<nuvio_core::badges::StreamBadgeCache>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<nuvio_core::badges::StreamBadgeCache>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

#[allow(dead_code)]
fn apply_stream_badges(
    streams: Vec<StreamItem>,
    filters: &[nuvio_core::badges::CompiledStreamBadgeFilter],
) -> Vec<StreamItem> {
    if filters.is_empty() {
        return streams;
    }
    streams
        .into_iter()
        .map(|mut stream| {
            let matched = nuvio_core::badges::matched_badges(&stream, filters);
            if !matched.is_empty() {
                stream.badges = nuvio_core::badges::merge_badges(&stream.badges, &matched);
            }
            stream
        })
        .collect()
}

#[tauri::command]
pub fn cancel_request(state: ActiveApi, request_id: String) {
    state.cancel_request(&request_id);
}

// ---------------------------------------------------------------- library

/// `LibraryUiState`: the active source's items and sections.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryUiState {
    pub source_mode: nuvio_trackers::tracking::LibrarySourceMode,
    pub items: Vec<LibraryItem>,
    pub sections: Vec<LibrarySection>,
    pub is_loaded: bool,
    pub is_loading: bool,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySection {
    #[serde(rename = "type")]
    pub kind: String,
    pub display_title: String,
    pub items: Vec<LibraryItem>,
}

/// The Trakt library snapshot (`TraktTrackingLibraryProvider.snapshot`), refreshed in the
/// background when stale (`ensureFresh`).
fn trakt_library_snapshot(
    app: &tauri::AppHandle,
    state: &ActiveApi,
) -> nuvio_trackers::trakt_library::TraktLibraryUiState {
    crate::trakt_library::spawn_refresh(app, false);
    app.state::<crate::trakt_library::TraktLibrary>()
        .snapshot(&state.shared())
}

#[tauri::command]
pub async fn library_list(app: tauri::AppHandle, state: ActiveApi) -> Result<Vec<LibraryItem>, String> {
    library_items(&app, &state)
}

/// Synchronous provider snapshot lookup for internal callers (calendar targets); reads the
/// cached projections without going through a Tauri command.
pub(crate) fn library_items(app: &tauri::AppHandle, state: &ActiveApi) -> Result<Vec<LibraryItem>, String> {
    if crate::trakt_library::is_active(state) {
        return Ok(trakt_library_snapshot(app, state).all_items);
    }
    if crate::mdblist_library::is_active(state) {
        crate::mdblist_library::spawn_refresh(app, false);
        return Ok(crate::mdblist_library::snapshot(app, &state.shared()).items);
    }
    if crate::simkl_library::is_active(state) {
        return Ok(crate::simkl_library::snapshot(app, &state.shared())
            .projection
            .items
            .clone());
    }
    state.database.load_library(state.profile()).map_err(error)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MdbListLibraryListsUi {
    pub options: Vec<nuvio_trackers::mdblist::library::MdbListLibraryListOption>,
    pub is_loading: bool,
}

/// `MdbListLibraryService.listOptions`: the MDBList lists shown in the Library lists picker.
#[tauri::command]
pub async fn mdblist_library_lists(
    app: tauri::AppHandle,
    state: ActiveApi,
) -> Result<MdbListLibraryListsUi, String> {
    let (options, is_loading) = crate::mdblist_library::list_options(&app, &state.shared());
    Ok(MdbListLibraryListsUi { options, is_loading })
}

/// `MdbListLibraryService.prepare`: starts an automatic refresh of the MDBList lists.
#[tauri::command]
pub async fn mdblist_library_prepare(app: tauri::AppHandle, state: ActiveApi) {
    crate::mdblist_library::prepare(&app, &state.shared());
}

/// The Manage Lists dialog's provider tabs and `LibraryManagementContext`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MdbListManagementTabs {
    pub tabs: Vec<nuvio_trackers::tracking_media::TrackingLibraryTab>,
    pub context: Option<String>,
}

/// `MdbListLibraryService.listOptions` tabs: the visible MDBList tabs for the Manage Lists dialog,
/// with the current `listManagementContext` (`None` when MDBList is not the library source).
#[tauri::command]
pub async fn mdblist_library_tabs(
    app: tauri::AppHandle,
    state: ActiveApi,
) -> Result<MdbListManagementTabs, String> {
    let api = state.shared();
    Ok(MdbListManagementTabs {
        tabs: crate::mdblist_library::tabs(&app, &api),
        context: crate::mdblist_library::management_context(&app, &api),
    })
}

/// `MdbListLibraryWriter.createList`.
#[tauri::command]
pub async fn mdblist_library_create_list(
    app: tauri::AppHandle,
    state: ActiveApi,
    context: String,
    name: String,
    privacy: String,
) -> Result<(), String> {
    crate::mdblist_library::create_list(&app, &state.shared(), &context, &name, &privacy).await
}

/// `MdbListLibraryWriter.updateList`.
#[tauri::command]
pub async fn mdblist_library_update_list(
    app: tauri::AppHandle,
    state: ActiveApi,
    context: String,
    key: String,
    name: String,
    privacy: String,
) -> Result<(), String> {
    crate::mdblist_library::update_list(&app, &state.shared(), &context, &key, &name, &privacy).await
}

/// `MdbListLibraryWriter.deleteList`.
#[tauri::command]
pub async fn mdblist_library_delete_list(
    app: tauri::AppHandle,
    state: ActiveApi,
    context: String,
    key: String,
) -> Result<(), String> {
    crate::mdblist_library::delete_list(&app, &state.shared(), &context, &key).await
}

/// `MdbListLibraryService.setListVisible`: shows or hides a list in the Library.
#[tauri::command]
pub async fn mdblist_library_set_list_visible(
    app: tauri::AppHandle,
    state: ActiveApi,
    key: String,
    visible: bool,
) -> Result<(), String> {
    crate::mdblist_library::set_list_visible(&app, &state.shared(), &key, visible).await
}

/// The MDBList provider sort order of one list (`observeAddedOrder`/`observeReleaseOrder`);
/// `None` when the active library source has no provider sorter or the option is not one.
#[tauri::command]
pub async fn library_provider_order(
    app: tauri::AppHandle,
    state: ActiveApi,
    list_key: String,
    sort_option: String,
) -> Result<Option<Vec<String>>, String> {
    crate::mdblist_library::order_keys(&app, &state.shared(), &list_key, &sort_option).await
}

/// `LibraryRepository.publish`: the provider snapshot (one section per non-empty list) when a
/// provider is the library source; otherwise the local items, whose sections the screen
/// groups by type.
#[tauri::command]
pub async fn library_state(app: tauri::AppHandle, state: ActiveApi) -> Result<LibraryUiState, String> {
    if crate::trakt_library::is_active(&state) {
        let snapshot = trakt_library_snapshot(&app, &state);
        let sections = snapshot
            .list_tabs
            .iter()
            .filter_map(|tab| {
                let items = snapshot.entries_by_list.get(&tab.key)?;
                (!items.is_empty()).then(|| LibrarySection {
                    kind: tab.key.clone(),
                    display_title: tab.title.clone(),
                    items: items.clone(),
                })
            })
            .collect();
        return Ok(LibraryUiState {
            source_mode: nuvio_trackers::tracking::LibrarySourceMode::Trakt,
            items: snapshot.all_items,
            sections,
            is_loaded: snapshot.has_loaded,
            is_loading: snapshot.is_loading,
            error_message: snapshot.error_message,
        });
    }
    if crate::mdblist_library::is_active(&state) {
        crate::mdblist_library::spawn_refresh(&app, false);
        let snapshot = crate::mdblist_library::snapshot(&app, &state.shared());
        return Ok(LibraryUiState {
            source_mode: nuvio_trackers::tracking::LibrarySourceMode::MdbList,
            items: snapshot.items,
            sections: snapshot
                .sections
                .into_iter()
                .map(|(tab, items)| LibrarySection {
                    kind: tab.key,
                    display_title: tab.title,
                    items,
                })
                .collect(),
            is_loaded: snapshot.has_loaded,
            is_loading: snapshot.is_loading,
            error_message: snapshot.error_message,
        });
    }
    if crate::simkl_library::is_active(&state) {
        let snapshot = crate::simkl_library::snapshot(&app, &state.shared());
        return Ok(LibraryUiState {
            source_mode: nuvio_trackers::tracking::LibrarySourceMode::Simkl,
            items: snapshot.projection.items.clone(),
            sections: snapshot
                .projection
                .sections
                .iter()
                .map(|section| LibrarySection {
                    kind: section.key.clone(),
                    display_title: section.title.clone(),
                    items: section.items.clone(),
                })
                .collect(),
            is_loaded: snapshot.has_loaded,
            is_loading: snapshot.is_loading,
            error_message: snapshot.error_message,
        });
    }
    Ok(LibraryUiState {
        source_mode: nuvio_trackers::tracking::LibrarySourceMode::Local,
        items: state.database.load_library(state.profile()).map_err(error)?,
        sections: Vec::new(),
        is_loaded: true,
        is_loading: false,
        error_message: None,
    })
}

/// `toggleSaved` routed to the Trakt source: the watchlist membership flips.
async fn toggle_trakt_saved(
    app: &tauri::AppHandle,
    state: &ActiveApi,
    item: &LibraryItem,
) -> Result<(), String> {
    let api = state.shared();
    let library = app.state::<crate::trakt_library::TraktLibrary>();
    let was_saved = library.snapshot(&api).contains(&item.id, Some(&item.kind));
    library.toggle_saved(app, &api, item).await?;
    // `withAddonLibraryEvent`.
    let is_saved = library.snapshot(&api).contains(&item.id, Some(&item.kind));
    if was_saved != is_saved {
        crate::addon_events::dispatch_library(
            app,
            &item.kind,
            &item.id,
            if is_saved {
                nuvio_addons::events::AddonLibraryAction::LibraryAdd
            } else {
                nuvio_addons::events::AddonLibraryAction::LibraryRemove
            },
        );
    }
    Ok(())
}

/// `toggleSaved` routed to the MDBList source, with `withAddonLibraryEvent`.
async fn toggle_mdblist_saved(
    app: &tauri::AppHandle,
    state: &ActiveApi,
    item: &LibraryItem,
) -> Result<(), String> {
    let api = state.shared();
    let was_saved = crate::mdblist_library::contains(app, &api, &item.id, Some(&item.kind));
    crate::mdblist_library::toggle_saved(app, &api, item).await?;
    let is_saved = crate::mdblist_library::contains(app, &api, &item.id, Some(&item.kind));
    if was_saved != is_saved {
        crate::addon_events::dispatch_library(
            app,
            &item.kind,
            &item.id,
            if is_saved {
                nuvio_addons::events::AddonLibraryAction::LibraryAdd
            } else {
                nuvio_addons::events::AddonLibraryAction::LibraryRemove
            },
        );
    }
    Ok(())
}

/// The error prefix of a library change that needs `TrackingMembershipRemovalConfirmation`; the
/// provider's storage id follows. The UI asks and retries with `confirmedRemovalProviders`.
pub const REMOVAL_CONFIRMATION_REQUIRED: &str = "removal-confirmation-required:";

/// `toggleSaved` routed to the Simkl source, with `withAddonLibraryEvent`.
async fn toggle_simkl_saved(
    app: &tauri::AppHandle,
    state: &ActiveApi,
    item: &LibraryItem,
    confirmed_removal_providers: &[String],
) -> Result<Vec<crate::library_membership::MembershipResolution>, String> {
    let api = state.shared();
    let was_saved = crate::simkl_library::contains(app, &api, &item.id, Some(&item.kind));
    let confirmed = confirmed_removal_providers
        .iter()
        .any(|provider| provider == nuvio_trackers::tracking::TrackingProviderId::Simkl.storage_id());
    let rewrite = crate::simkl_library::toggle_saved(app, &api, item, confirmed).await?;
    let is_saved = crate::simkl_library::contains(app, &api, &item.id, Some(&item.kind));
    if was_saved != is_saved {
        crate::addon_events::dispatch_library(
            app,
            &item.kind,
            &item.id,
            if is_saved {
                nuvio_addons::events::AddonLibraryAction::LibraryAdd
            } else {
                nuvio_addons::events::AddonLibraryAction::LibraryRemove
            },
        );
    }
    Ok(rewrite.into_iter().collect())
}

/// `TrackingMembershipApplyResult` of a save: the provider rewrites, and the status a title new
/// to the Nuvio library started with.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryAddResult {
    pub rewrites: Vec<crate::library_membership::MembershipResolution>,
    pub added_status: Option<&'static str>,
}

/// `toggleSaved` → add, for `showLibraryToggleFeedback`.
#[tauri::command]
pub async fn library_add(
    app: tauri::AppHandle,
    state: ActiveApi,
    mut item: LibraryItem,
    confirmed_removal_providers: Option<Vec<String>>,
) -> Result<LibraryAddResult, String> {
    let confirmed_removal_providers = confirmed_removal_providers.unwrap_or_default();
    if nuvio_core::library::is_server_item_id(Some(&item.id))
        && (crate::trakt_library::is_active(&state)
            || crate::mdblist_library::is_active(&state)
            || crate::simkl_library::is_active(&state))
    {
        return Err(crate::library_membership::LIBRARY_SERVER_TITLE_UNSUPPORTED.into());
    }
    if crate::trakt_library::is_active(&state) {
        toggle_trakt_saved(&app, &state, &item).await?;
        emit_library_changed(&app);
        return Ok(LibraryAddResult::default());
    }
    if crate::mdblist_library::is_active(&state) {
        toggle_mdblist_saved(&app, &state, &item).await?;
        emit_library_changed(&app);
        return Ok(LibraryAddResult::default());
    }
    if crate::simkl_library::is_active(&state) {
        let rewrites = toggle_simkl_saved(&app, &state, &item, &confirmed_removal_providers).await?;
        emit_library_changed(&app);
        return Ok(LibraryAddResult {
            rewrites,
            added_status: None,
        });
    }
    let kind = item.kind.clone();
    let id = item.id.clone();
    // `toggleLocalSavedInternal`: saved now, with the status its watch history gives.
    let mut added_status = None;
    if crate::library_membership::local_item(&state.shared(), &kind, &id)?.is_none() {
        item.saved_at_epoch_ms = nuvio_core::release_date::now_epoch_ms();
        item.status_updated_at = 0;
        let status = crate::library_status::initial_status(&app, &state.shared(), &item);
        item.status = Some(status);
        added_status = Some(status.wire_value());
    }
    state
        .database
        .upsert_library_item(state.profile(), &item)
        .map_err(error)?;
    state.notify(Change::Library);
    crate::addon_events::dispatch_library(
        &app,
        &kind,
        &id,
        nuvio_addons::events::AddonLibraryAction::LibraryAdd,
    );
    emit_library_changed(&app);
    Ok(LibraryAddResult {
        rewrites: Vec::new(),
        added_status,
    })
}

#[tauri::command]
pub async fn library_remove(
    app: tauri::AppHandle,
    state: ActiveApi,
    kind: String,
    id: String,
    confirmed_removal_providers: Option<Vec<String>>,
) -> Result<bool, String> {
    let confirmed_removal_providers = confirmed_removal_providers.unwrap_or_default();
    if nuvio_core::library::is_server_item_id(Some(&id))
        && (crate::trakt_library::is_active(&state)
            || crate::mdblist_library::is_active(&state)
            || crate::simkl_library::is_active(&state))
    {
        return Err(crate::library_membership::LIBRARY_SERVER_TITLE_UNSUPPORTED.into());
    }
    if crate::trakt_library::is_active(&state) {
        let api = state.shared();
        let snapshot = app.state::<crate::trakt_library::TraktLibrary>().snapshot(&api);
        let item = snapshot
            .find(&id)
            .filter(|item| {
                nuvio_trackers::trakt_library::normalize_type(&item.kind)
                    == nuvio_trackers::trakt_library::normalize_type(&kind)
            })
            .cloned()
            .unwrap_or_else(|| LibraryItem {
                id: id.clone(),
                kind: kind.clone(),
                name: id.clone(),
                imdb_id: id.starts_with("tt").then(|| id.clone()),
                ..LibraryItem::default()
            });
        toggle_trakt_saved(&app, &state, &item).await?;
        emit_library_changed(&app);
        return Ok(true);
    }
    if crate::mdblist_library::is_active(&state) {
        let item =
            crate::mdblist_library::find(&app, &state.shared(), &id, Some(&kind)).unwrap_or_else(|| {
                LibraryItem {
                    id: id.clone(),
                    kind: kind.clone(),
                    name: id.clone(),
                    imdb_id: id.starts_with("tt").then(|| id.clone()),
                    ..LibraryItem::default()
                }
            });
        toggle_mdblist_saved(&app, &state, &item).await?;
        emit_library_changed(&app);
        return Ok(true);
    }
    if crate::simkl_library::is_active(&state) {
        let item = crate::simkl_library::find(&app, &state.shared(), &id, Some(&kind)).unwrap_or_else(|| {
            LibraryItem {
                id: id.clone(),
                kind: kind.clone(),
                name: id.clone(),
                imdb_id: id.starts_with("tt").then(|| id.clone()),
                ..LibraryItem::default()
            }
        });
        toggle_simkl_saved(&app, &state, &item, &confirmed_removal_providers).await?;
        emit_library_changed(&app);
        return Ok(true);
    }
    let removed = state
        .database
        .remove_library_item(state.profile(), &kind, &id)
        .map_err(error)?;
    if removed {
        state.notify(Change::Library);
        crate::addon_events::dispatch_library(
            &app,
            &kind,
            &id,
            nuvio_addons::events::AddonLibraryAction::LibraryRemove,
        );
    }
    if removed {
        emit_library_changed(&app);
    }
    Ok(removed)
}

/// `library-changed`: the library rows changed (local mutation, provider projection or cloud).
pub(crate) fn emit_library_changed(app: &tauri::AppHandle) {
    use tauri::Emitter;
    let _ = app.emit("library-changed", ());
}

/// `LibraryRepository.isSaved`: the active provider's lists, or the local library.
#[tauri::command]
pub async fn library_contains(
    app: tauri::AppHandle,
    state: ActiveApi,
    kind: String,
    id: String,
) -> Result<bool, String> {
    if crate::trakt_library::is_active(&state) {
        return Ok(trakt_library_snapshot(&app, &state).contains(&id, Some(&kind)));
    }
    if crate::mdblist_library::is_active(&state) {
        return Ok(crate::mdblist_library::contains(
            &app,
            &state.shared(),
            &id,
            Some(&kind),
        ));
    }
    if crate::simkl_library::is_active(&state) {
        return Ok(crate::simkl_library::contains(
            &app,
            &state.shared(),
            &id,
            Some(&kind),
        ));
    }
    state
        .database
        .is_in_library(state.profile(), &kind, &id)
        .map_err(error)
}

// ---------------------------------------------------------------- search history

const RECENT_SEARCHES_ENABLED_KEY: &str = "recent_searches_enabled";
const DISCOVER_CATALOG_KEY: &str = "discover_catalog_key";

fn recent_searches_enabled(state: &ApiState) -> bool {
    state
        .get_setting(RECENT_SEARCHES_ENABLED_KEY)
        .ok()
        .flatten()
        .map(|value| !value.trim().eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

#[tauri::command]
pub async fn search_history(state: ActiveApi) -> Result<Vec<String>, String> {
    if !recent_searches_enabled(&state) {
        return Ok(Vec::new());
    }
    let mut entries = state.database.search_history(state.profile()).map_err(error)?;
    entries.retain(|query| query.trim().encode_utf16().count() >= 2);
    Ok(entries)
}

#[tauri::command]
pub async fn search_history_add(state: ActiveApi, query: String) -> Result<(), String> {
    if !recent_searches_enabled(&state) || query.trim().encode_utf16().count() < 2 {
        return Ok(());
    }
    state
        .database
        .add_search_query(state.profile(), &query, now_epoch_ms())
        .map_err(error)
}

#[tauri::command]
pub async fn search_history_enabled(state: ActiveApi) -> Result<bool, String> {
    Ok(recent_searches_enabled(&state))
}

#[tauri::command]
pub async fn search_history_enabled_set(state: ActiveApi, enabled: bool) -> Result<bool, String> {
    state
        .set_setting(
            RECENT_SEARCHES_ENABLED_KEY,
            if enabled { "true" } else { "false" },
        )
        .map_err(error)?;
    Ok(enabled)
}

#[tauri::command]
pub async fn discover_catalog_key(state: ActiveApi) -> Result<Option<String>, String> {
    state
        .get_setting(DISCOVER_CATALOG_KEY)
        .map(|value| {
            value
                .map(|key| key.trim().to_owned())
                .filter(|key| !key.is_empty())
        })
        .map_err(error)
}

#[tauri::command]
pub async fn discover_catalog_key_set(state: ActiveApi, key: String) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        state.remove_setting(DISCOVER_CATALOG_KEY).map_err(error)
    } else {
        state.set_setting(DISCOVER_CATALOG_KEY, key).map_err(error)
    }
}

#[tauri::command]
pub async fn search_history_remove(state: ActiveApi, query: String) -> Result<(), String> {
    state
        .database
        .remove_search_query(state.profile(), &query)
        .map_err(error)
}

#[tauri::command]
pub async fn search_history_clear(state: ActiveApi) -> Result<(), String> {
    state
        .database
        .clear_search_history(state.profile())
        .map_err(error)
}

// ---------------------------------------------------------------- settings

#[tauri::command]
pub async fn settings_get(state: ActiveApi, key: String) -> Result<Option<String>, String> {
    reserved(&state, &key)?;
    state.get_setting(&key).map_err(error)
}

/// Keys the shell owns: the cache and installation ids, profiles, PIN caches, avatars and the
/// pending device wipe.
fn reserved(state: &ApiState, key: &str) -> Result<(), String> {
    let scoped = nuvio_storage::profile_setting_key(key, state.profile());
    if [key, scoped.as_str()].iter().any(|key| {
        matches!(*key, "account.cache_id" | "client_instance_id") || nuvio_sync::reserved_setting(key)
    }) {
        return Err("Reserved setting".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn settings_set(state: ActiveApi, key: String, value: String) -> Result<(), String> {
    reserved(&state, &key)?;
    // Only `crate::home_layout` writes the Home layout, under its lock (LAY-04).
    let scoped = nuvio_storage::profile_setting_key(&key, state.profile());
    if [key.as_str(), scoped.as_str()]
        .iter()
        .any(|key| crate::home_layout::is_layout_key(key))
    {
        return Err("Reserved setting".into());
    }
    state.set_setting(&key, &value).map_err(error)?;
    if nuvio_sync::settings_blob::OWNED
        .iter()
        .any(|owned| owned.local == key)
        || nuvio_sync::settings_blob::OWNED_PAYLOADS
            .iter()
            .any(|(_, local)| *local == key)
    {
        state.notify(Change::ProfileSettings);
    }
    Ok(())
}

/// Diagnostics for the settings screen: addon count, image cache usage and app data paths.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageDiagnostics {
    pub addons: usize,
    pub library_items: usize,
    pub image_cache_bytes: u64,
    pub image_cache_entries: usize,
    pub image_cache_dir: String,
}

#[tauri::command]
pub async fn storage_diagnostics(state: ActiveApi) -> Result<StorageDiagnostics, String> {
    let (image_cache_bytes, image_cache_entries) = state.images.stats();
    Ok(StorageDiagnostics {
        addons: state.repository().load().map_err(error)?.len(),
        library_items: state.database.load_library(state.profile()).map_err(error)?.len(),
        image_cache_bytes,
        image_cache_entries,
        image_cache_dir: state.images.dir().display().to_string(),
    })
}

// ---------------------------------------------------------------- legacy import

/// What `Nuvio Compose` (`%APPDATA%\Nuvio`) contains for this profile. The import is read-only:
/// nothing is ever written, renamed or locked in that folder.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportSummary {
    pub source_dir: Option<String>,
    pub available: bool,
    pub applied: bool,
    pub addons: usize,
    pub addons_failed: usize,
    pub library: usize,
    pub theme: Option<String>,
    pub amoled: Option<bool>,
    pub custom_theme: bool,
    pub nav_bar_style: Option<String>,
    pub home_catalog: bool,
    pub player_settings: bool,
    /// A registered account is signed in: the import is refused, since its writes would be
    /// pushed to the account (upstream has no import at all).
    pub signed_in: bool,
}

impl LegacyImportSummary {
    fn unavailable(source_dir: Option<String>, signed_in: bool) -> Self {
        Self {
            source_dir,
            available: false,
            applied: false,
            addons: 0,
            addons_failed: 0,
            library: 0,
            theme: None,
            amoled: None,
            custom_theme: false,
            nav_bar_style: None,
            home_catalog: false,
            player_settings: false,
            signed_in,
        }
    }
}

/// Why `legacy_import` refuses to apply, if it does. Upstream has no import: its addon, library,
/// Home and settings pushes only follow edits of the current state, so the port never lets an
/// import of local Nuvio Compose data reach a registered account (it would replace the
/// profile's addon list and resurrect library items deleted on other devices). Guests import
/// freely; signing in later starts from an empty local account.
pub(crate) fn legacy_import_refusal(apply: bool, signed_in: bool) -> Option<&'static str> {
    (apply && signed_in).then_some(LEGACY_IMPORT_SIGNED_IN)
}

pub(crate) const LEGACY_IMPORT_SIGNED_IN: &str =
    "Sign out of your Nuvio account to import: imported data would replace what your account syncs.";

/// Imports the `.properties` stores of NuvioDesktop for the current profile. `apply = false`
/// only scans and returns the counts. Addons are fetched in parallel (their manifests are
/// required before Home can query them); failures stay installed as pending entries.
#[tauri::command]
pub async fn legacy_import(
    app: tauri::AppHandle,
    state: ActiveApi,
    apply: bool,
) -> Result<LegacyImportSummary, String> {
    let signed_in = match app.state::<crate::auth::Shell>().accounts() {
        Ok(accounts) => accounts.cloud_database().await.is_some(),
        Err(_) => false,
    };
    if let Some(refusal) = legacy_import_refusal(apply, signed_in) {
        return Err(refusal.to_owned());
    }
    let Some(root) = nuvio_storage::legacy::default_legacy_dir() else {
        return Ok(LegacyImportSummary::unavailable(None, signed_in));
    };
    let storage = nuvio_storage::LegacyDesktopStorage::new(&root);
    let source_dir = Some(root.display().to_string());
    if !storage.exists() {
        return Ok(LegacyImportSummary::unavailable(source_dir, signed_in));
    }
    let snapshot = storage.snapshot(state.profile()).map_err(error)?;
    let mut summary = LegacyImportSummary {
        source_dir,
        available: true,
        applied: false,
        addons: snapshot.addons.len(),
        addons_failed: 0,
        library: snapshot.library.len(),
        theme: snapshot.theme.map(|theme| theme.key().to_string()),
        amoled: snapshot.amoled,
        custom_theme: snapshot.custom_theme_colors.is_some(),
        nav_bar_style: snapshot.nav_bar_style.map(|style| style.key().to_string()),
        home_catalog: snapshot.home_catalog_settings.is_some(),
        player_settings: snapshot.player_settings.is_some(),
        signed_in,
    };
    if !apply {
        return Ok(summary);
    }

    let client = state.client.clone();
    let mut imported = Vec::new();
    let mut seen = HashSet::new();
    // Keep the number of concurrent manifest requests small: imports usually have < 20 addons.
    // An empty addons store must not wipe the user's current list.
    for chunk in snapshot.addons.chunks(4) {
        let results = futures::future::join_all(chunk.iter().map(|addon| {
            let client = client.clone();
            async move {
                match client.fetch_manifest(&addon.url, true).await {
                    Ok(manifest) => {
                        let mut managed =
                            ManagedAddon::pending(manifest.transport_url.clone(), addon.enabled);
                        managed.manifest = Some(manifest);
                        (managed, false)
                    }
                    Err(failure) => {
                        let mut managed = ManagedAddon::pending(addon.url.clone(), addon.enabled);
                        managed.error_message = Some(failure.to_string());
                        (managed, true)
                    }
                }
            }
        }))
        .await;
        for (managed, failed) in results {
            if seen.insert(managed.manifest_url.clone()) {
                if failed {
                    summary.addons_failed += 1;
                }
                imported.push(managed);
            }
        }
    }
    if !snapshot.addons.is_empty() {
        state.repository().replace_all(&imported).map_err(error)?;
    }

    if let Some(theme) = &summary.theme {
        state.set_setting("theme.key", theme).map_err(error)?;
    }
    if let Some(amoled) = summary.amoled {
        state
            .set_setting("theme.amoled", if amoled { "true" } else { "false" })
            .map_err(error)?;
    }
    if let Some(colors) = snapshot.custom_theme_colors {
        state
            .set_setting("theme.custom", &colors.encode())
            .map_err(error)?;
    }
    if let Some(layout) = snapshot.navigation_layout {
        state
            .set_setting(NAVIGATION_LAYOUT_KEY, layout.name())
            .map_err(error)?;
    }
    if let Some(style) = &summary.nav_bar_style {
        state.set_setting(NAV_BAR_STYLE_KEY, style).map_err(error)?;
    }
    if let Some(payload) = &snapshot.home_catalog_settings {
        // Guests only (`legacy_import_refusal`): a guest never pushes.
        crate::home_layout::replace(&state, HomeCatalogSettings::decode(Some(payload)))?;
    }
    if let Some(player) = &snapshot.player_settings {
        write_player_settings(&state, player)?;
    }
    for item in &snapshot.library {
        state
            .database
            .upsert_library_item(state.profile(), item)
            .map_err(error)?;
    }
    summary.applied = true;
    for change in [
        Change::Addons,
        Change::Library,
        Change::HomeCatalog,
        Change::ProfileSettings,
    ] {
        state.notify(change);
    }
    Ok(summary)
}

#[tauri::command]
pub async fn home_catalog_settings_get(state: ActiveApi) -> Result<HomeCatalogSettings, String> {
    crate::home_layout::read(&state).map(|snapshot| snapshot.settings)
}

/// The stored Home layout with the revision its writers name (`crate::home_layout`).
#[tauri::command]
pub async fn home_catalog_settings_read(
    state: ActiveApi,
) -> Result<crate::home_layout::HomeLayoutSnapshot, String> {
    crate::home_layout::read(&state)
}

/// `syncCatalogs` / `syncCollections` → `persist()`: the screens' normalization of the stored
/// copy `revision`. Stays on this device: upstream never pushes a normalization.
#[tauri::command]
pub async fn home_catalog_settings_normalize(
    state: ActiveApi,
    revision: String,
    settings: HomeCatalogSettings,
) -> Result<crate::home_layout::HomeLayoutWrite, String> {
    crate::home_layout::write(&state, &revision, settings, crate::home_layout::Writer::Normalize)
}

/// A user change to the stored copy `revision` (`HomeCatalogSettingsRepository`'s setters).
/// `push` follows the setter: `triggerPush()` for the catalog list, titles, order, the catalog
/// type and unreleased switches and Reset; none for the hero switch, the hero sources and
/// "Follow addons order".
#[tauri::command]
pub async fn home_catalog_settings_update(
    state: ActiveApi,
    revision: String,
    settings: HomeCatalogSettings,
    push: bool,
) -> Result<crate::home_layout::HomeLayoutWrite, String> {
    crate::home_layout::write(
        &state,
        &revision,
        settings,
        crate::home_layout::Writer::User { push },
    )
}

// ---------------------------------------------------------------- player settings

/// The stored `resize_mode` (`PlayerResizeMode.name`), Fit when unset or unknown.
pub(crate) fn load_resize_mode(state: &ApiState) -> nuvio_core::ResizeMode {
    state
        .get_setting("resize_mode")
        .ok()
        .flatten()
        .and_then(|value| nuvio_core::ResizeMode::from_storage_name(value.trim()))
        .unwrap_or(nuvio_core::ResizeMode::Fit)
}

/// `PlayerSettingsRepository.uiState` over the desktop keys (`player_settings_get`).
/// `PlayerSettingsStorage.desktop.kt:47`: the device-local external player choice.
pub(crate) const EXTERNAL_PLAYER_ENABLED_KEY: &str = "desktop_external_player_enabled";

pub(crate) fn load_player_settings(state: &ApiState) -> Result<PlayerSettings, String> {
    let defaults = PlayerSettings::default();
    let boolean = |key: &str, default: bool| -> Result<bool, String> {
        Ok(state
            .get_setting(key)
            .map_err(error)?
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(default))
    };
    Ok(PlayerSettings {
        show_loading_overlay: boolean("show_loading_overlay", defaults.show_loading_overlay)?,
        show_player_loading_status: boolean(
            "show_player_loading_status",
            defaults.show_player_loading_status,
        )?,
        pause_overlay_enabled: boolean("pause_overlay_enabled", defaults.pause_overlay_enabled)?,
        show_parental_guide: boolean("show_parental_guide", defaults.show_parental_guide)?,
        resize_mode: load_resize_mode(state),
        hold_to_speed_enabled: boolean("hold_to_speed_enabled", defaults.hold_to_speed_enabled)?,
        hold_to_speed_value: state
            .get_setting("hold_to_speed_value")
            .map_err(error)?
            .and_then(|value| value.trim().parse::<f32>().ok())
            .unwrap_or(defaults.hold_to_speed_value),
        android_exo_chapters_enabled: boolean(CHAPTERS_ENABLED_KEY, defaults.android_exo_chapters_enabled)?,
        chapter_title_enabled: boolean(CHAPTER_TITLE_ENABLED_KEY, defaults.chapter_title_enabled)?,
        // Upstream desktop supports the external player (`AppFeaturePolicy.desktop.kt:18`,
        // `externalPlayerSupported = true`), so these two preferences are read as stored; the
        // policy check keeps them forced off on targets that disable the feature. The choice is
        // the device-local `desktop_external_player_enabled` (`PlayerSettingsStorage.desktop.kt:47,
        // 296`), the key `write_player_settings` and the external player launch use.
        external_player_enabled: nuvio_core::app_feature_policy::DESKTOP.external_player_supported
            && boolean(EXTERNAL_PLAYER_ENABLED_KEY, false)?,
        external_player_forward_subtitles: nuvio_core::app_feature_policy::DESKTOP.external_player_supported
            && boolean("external_player_forward_subtitles", false)?,
        // `externalPlayerSendSkipSegments = !isDesktop && ...` (`PlayerSettingsRepository.kt:395`):
        // always off on desktop, where its switch is not shown.
        external_player_send_skip_segments: false,
        external_player_id: state
            .get_setting("desktop_external_player_id")
            .map_err(error)?
            .filter(|value| !value.trim().is_empty())
            .or_else(|| Some("system".to_string())),
        decoder_priority: state
            .get_setting("decoder_priority")
            .map_err(error)?
            .and_then(|value| value.trim().parse::<i32>().ok())
            .map(nuvio_core::DecoderPriority::from_i32)
            .unwrap_or(defaults.decoder_priority),
        nvidia_rtx_super_resolution_enabled: boolean(
            "nvidia_rtx_super_resolution_enabled",
            defaults.nvidia_rtx_super_resolution_enabled,
        )?,
        nvidia_rtx_hdr_enabled: boolean("nvidia_rtx_hdr_enabled", defaults.nvidia_rtx_hdr_enabled)?,
    })
}

#[tauri::command]
pub fn player_settings_get(state: ActiveApi) -> Result<PlayerSettings, String> {
    load_player_settings(&state)
}

/// `PlayerSettingsRepository.setResizeMode`: stores `PlayerResizeMode.name` and notifies the
/// profile settings push.
pub(crate) fn save_resize_mode(state: &ApiState, mode: nuvio_core::ResizeMode) -> Result<(), String> {
    state
        .set_setting("resize_mode", mode.storage_name())
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    Ok(())
}

#[tauri::command]
pub fn player_settings_set(state: ActiveApi, settings: PlayerSettings) -> Result<PlayerSettings, String> {
    write_player_settings(&state, &settings)?;
    state.notify(Change::ProfileSettings);
    player_settings_get(state)
}

fn write_player_settings(state: &ApiState, settings: &PlayerSettings) -> Result<(), String> {
    let set = |key: &str, value: &str| state.set_setting(key, value).map_err(error);
    let set_bool = |key: &str, value: bool| set(key, if value { "true" } else { "false" });
    set_bool("show_loading_overlay", settings.show_loading_overlay)?;
    set_bool("show_player_loading_status", settings.show_player_loading_status)?;
    set_bool("pause_overlay_enabled", settings.pause_overlay_enabled)?;
    set_bool("show_parental_guide", settings.show_parental_guide)?;
    set("resize_mode", settings.resize_mode.storage_name())?;
    set_bool("hold_to_speed_enabled", settings.hold_to_speed_enabled)?;
    set("hold_to_speed_value", &settings.hold_to_speed_value.to_string())?;
    set_bool(CHAPTERS_ENABLED_KEY, settings.android_exo_chapters_enabled)?;
    set_bool(CHAPTER_TITLE_ENABLED_KEY, settings.chapter_title_enabled)?;
    // Desktop supports the external player (`AppFeaturePolicy.desktop.kt:18`): the
    // enabled/forward setters persist normally; the policy check keeps them no-ops on targets
    // that disable the feature (the player id is always stored).
    if nuvio_core::app_feature_policy::DESKTOP.external_player_supported {
        set_bool(EXTERNAL_PLAYER_ENABLED_KEY, settings.external_player_enabled)?;
        set_bool(
            "external_player_forward_subtitles",
            settings.external_player_forward_subtitles,
        )?;
    }
    // `external_player_send_skip_segments` is not written: desktop never calls its setter (the
    // switch is hidden, `PlaybackPlayerSettings.kt:102`), so a synced value from another device
    // is kept as stored.
    set(
        "decoder_priority",
        &settings.decoder_priority.as_i32().to_string(),
    )?;
    set_bool(
        "nvidia_rtx_super_resolution_enabled",
        settings.nvidia_rtx_super_resolution_enabled,
    )?;
    set_bool("nvidia_rtx_hdr_enabled", settings.nvidia_rtx_hdr_enabled)?;
    if let Some(id) = settings
        .external_player_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
    {
        set("desktop_external_player_id", id)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- external open

/// Opens an `http(s)` URL with the system default handler. Used by the external-player
/// preference and the addon Configure action; no shell interpolation is involved.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("Only http(s) URLs can be opened.".to_string());
    }
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("rundll32");
        command.args(["url.dll,FileProtocolHandler", url]);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(url);
        command
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|failure| format!("Could not open the browser: {failure}"))
}

/// Fetches a manifest before install so the UI can ask for tracking consent
/// (`isTrackingAddon` = a `player` or `library` resource).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonInspection {
    pub manifest: AddonManifest,
    pub tracking: bool,
}

/// `AddonRepository.addAddon` order (`AddonRepository.kt:203-228`): the primary-addons refusal and
/// the already-installed check come before any request.
#[tauri::command]
pub async fn addon_inspect(state: ActiveApi, url: String) -> Result<AddonInspection, String> {
    state.ensure_own_addons()?;
    state.repository().ensure_not_installed(&url).map_err(error)?;
    let manifest = state.client.fetch_manifest(&url, true).await.map_err(error)?;
    let tracking = manifest
        .resources
        .iter()
        .any(|resource| resource.name == "player" || resource.name == "library");
    Ok(AddonInspection { manifest, tracking })
}

/// The URLs whose hosts may serve images from loopback/LAN (SEC-04): the active profile's addon
/// manifest URLs and media server addresses.
pub(crate) fn configured_local_target_urls(state: &ApiState) -> Vec<String> {
    let mut urls: Vec<String> = AddonRepository::new(Arc::clone(&state.database), state.addon_profile())
        .load()
        .map(|addons| addons.into_iter().map(|addon| addon.manifest_url).collect())
        .unwrap_or_default();
    urls.extend(crate::servers::configured_addresses(state));
    urls
}

/// The Supporters & Contributors endpoints (`CommunityConfig` defaults, `composeApp/build.gradle.kts`
/// at `9419c682c`). Blank values are not configured, as upstream.
const COMMUNITY_CONTRIBUTIONS_URL: &str = "";
const COMMUNITY_SUPPORTERS_WALL_URL: &str = "https://nuvio.tv/api/supporters/wall";
const COMMUNITY_DONATIONS_BASE_URL: &str = "";

/// `true` for the URLs `SupportersContributorsPage` requests: the contributions URL, the supporters
/// wall and `<donations base>/api/donations?view=recent` (SEC-04: `community_http_get` is not a
/// generic fetch).
fn is_community_endpoint(url: &str) -> bool {
    let donations_base = COMMUNITY_DONATIONS_BASE_URL.trim().trim_end_matches('/');
    let donations =
        (!donations_base.is_empty()).then(|| format!("{donations_base}/api/donations?view=recent"));
    [
        Some(COMMUNITY_CONTRIBUTIONS_URL.trim().to_string()),
        Some(COMMUNITY_SUPPORTERS_WALL_URL.trim().to_string()),
        donations,
    ]
    .into_iter()
    .flatten()
    .any(|endpoint| !endpoint.is_empty() && endpoint == url)
}

/// Builds the HTTP client from the saved network settings (`use IPv4 only` stays opt-in).
pub fn http_client(ipv4_only: bool) -> Result<HttpClient, nuvio_net::NetError> {
    HttpClient::new(NetConfig {
        ipv4_only,
        ..NetConfig::default()
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityHttpResponse {
    pub status: u16,
    pub body: String,
}

/// `httpRequestRaw` for the Supporters & Contributors community endpoints (GET, 1 MiB cap).
#[tauri::command]
pub async fn community_http_get(url: String) -> Result<CommunityHttpResponse, String> {
    let trimmed = url.trim();
    if !is_community_endpoint(trimmed) {
        return Err("not a community endpoint".into());
    }
    // The endpoints are https and never redirect into the LAN or another scheme.
    let guard = nuvio_net::target_guard::LocalTargetGuard::new();
    let http = HttpClient::guarded(NetConfig::default(), &guard).map_err(|error| error.to_string())?;
    let response = http
        .request_raw("GET", trimmed, &[], "", nuvio_net::DEFAULT_RAW_RESPONSE_MAX_BYTES)
        .await
        .map_err(|error| error.to_string())?;
    Ok(CommunityHttpResponse {
        status: response.status,
        body: response.body,
    })
}

// ---------------------------------------------------------------- appearance

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeOption {
    pub key: String,
    pub label: String,
    /// `accentGradient` stops, so the Appearance chips show each palette with its own brush.
    pub gradient: Vec<String>,
    /// `onSecondary`, the tint of the check / edit icon drawn on the chip.
    pub on_accent: String,
    /// `focusRing`, the selected chip's ring.
    pub focus_ring: String,
}

/// Everything the UI needs to paint the shell: the CSS custom properties of the palette plus the
/// list of themes for the Appearance screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeTokens {
    pub theme: String,
    pub amoled: bool,
    pub themes: Vec<ThemeOption>,
    pub nav_bar_style: String,
    pub nav_bar_glow: bool,
    /// `DesktopNavigationLayout` name (`Sidebar` or `TopBar`).
    pub navigation_layout: String,
    pub poster_style: PosterCardStyle,
    /// `CustomThemeColors.encode()` of the effective custom palette.
    pub custom_theme_colors: String,
    pub variables: HashMap<String, String>,
}

/// Keys match NuvioDesktop's `nuvio_theme_settings` / `nuvio_poster_card_style` stores.
const NAV_BAR_STYLE_KEY: &str = "nav_bar_style";
const NAV_BAR_GLOW_KEY: &str = "nav_bar_glow_enabled";
const NAVIGATION_LAYOUT_KEY: &str = "desktop_navigation_layout";
const POSTER_STYLE_KEY: &str = "poster_card_style";

#[tauri::command]
pub async fn appearance_tokens(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
) -> Result<ThemeTokens, String> {
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// Persists the theme and returns the new tokens, so the UI never waits for a second round trip.
#[tauri::command]
pub async fn appearance_set_theme(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
    theme: String,
    amoled: bool,
) -> Result<ThemeTokens, String> {
    let theme =
        nuvio_core::theme::AppTheme::from_key(&theme).ok_or_else(|| format!("unknown theme: {theme}"))?;
    state.set_setting("theme.key", theme.key()).map_err(error)?;
    state
        .set_setting("theme.amoled", if amoled { "true" } else { "false" })
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// Stores the custom palette (three colours, as `CustomThemeColors.encode` does) and selects it.
#[tauri::command]
pub async fn appearance_set_custom(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
    colors: String,
) -> Result<ThemeTokens, String> {
    let custom = nuvio_core::theme::CustomThemeColors::decode(Some(colors.as_str()));
    state
        .set_setting("theme.custom", &custom.encode())
        .map_err(error)?;
    state
        .set_setting("theme.key", nuvio_core::theme::AppTheme::Custom.key())
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// `ThemeSettingsRepository.setNavBarStyle` / `ThemeSettingsStorage.saveNavBarStyle`.
#[tauri::command]
pub async fn appearance_set_nav_bar_style(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
    style: String,
) -> Result<ThemeTokens, String> {
    let style = NavBarStyle::ALL
        .into_iter()
        .find(|candidate| candidate.key().eq_ignore_ascii_case(style.trim()))
        .ok_or_else(|| format!("unknown nav bar style: {style}"))?;
    state.set_setting(NAV_BAR_STYLE_KEY, style.key()).map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// `ThemeSettingsRepository.setNavBarGlowEnabled`.
#[tauri::command]
pub async fn appearance_set_nav_bar_glow(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
    enabled: bool,
) -> Result<ThemeTokens, String> {
    state
        .set_setting(NAV_BAR_GLOW_KEY, if enabled { "true" } else { "false" })
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// `ThemeSettingsRepository.setDesktopNavigationLayout`.
#[tauri::command]
pub async fn appearance_set_navigation_layout(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
    layout: String,
) -> Result<ThemeTokens, String> {
    let layout = nuvio_core::settings::DesktopNavigationLayout::from_name(Some(&layout));
    state
        .set_setting(NAVIGATION_LAYOUT_KEY, layout.name())
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// `PosterCardStyleRepository.set*`: persists the whole payload, as the Kotlin repository does.
#[tauri::command]
pub async fn appearance_set_poster_style(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
    style: PosterCardStyle,
) -> Result<ThemeTokens, String> {
    let normalized = style.normalized();
    state
        .set_setting(POSTER_STYLE_KEY, &normalized.encode())
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// `PosterCardStyleRepository.resetToDefaults` for the Poster Card Style section.
#[tauri::command]
pub async fn appearance_reset_poster_style(
    state: ActiveApi,
    membership: tauri::State<'_, crate::membership::MembershipShell>,
) -> Result<ThemeTokens, String> {
    let reset = PosterCardStyle::decode(state.get_setting(POSTER_STYLE_KEY).map_err(error)?.as_deref())
        .reset_to_defaults();
    state
        .set_setting(POSTER_STYLE_KEY, &reset.encode())
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    current_appearance_tokens(&state, &membership.access_snapshot())
}

/// `MetaScreenSettingsRepository.ensureLoaded` + `uiState`: the stored payload, normalized. As
/// `ensureLoaded` persists after loading, a payload that normalizes differently is written back.
#[tauri::command]
pub async fn meta_screen_settings_get(state: ActiveApi) -> Result<MetaScreenSettings, String> {
    load_meta_screen_settings(&state)
}

/// One `MetaScreenSettingsRepository` setter (`publish` + `persist`); returns the new state.
#[tauri::command]
pub async fn meta_screen_settings_update(
    state: ActiveApi,
    change: MetaScreenSettingsChange,
) -> Result<MetaScreenSettings, String> {
    let mut settings = load_meta_screen_settings(&state)?;
    settings.apply(change);
    state
        .set_setting(meta_screen::STORAGE_KEY, &settings.encode())
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    Ok(settings)
}

/// The subtitle rows of `PlaybackSubtitleSettings` (`PlayerSettingsRepository`: preferred and
/// secondary subtitle language, `stripSdh`, `useForcedSubtitles`, `showOnlyPreferredLanguages`).
/// Stored per profile under the upstream keys and synced in `player_settings`.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleSettings {
    pub preferred_language: String,
    #[serde(default)]
    pub secondary_language: Option<String>,
    pub strip_sdh: bool,
    pub use_forced_subtitles: bool,
    pub show_only_preferred_languages: bool,
    /// Read-only: whether a real preferred language exists (`hasPreferredSubtitleLanguage`).
    #[serde(default)]
    pub has_preferred_language: bool,
}

const PREFERRED_SUBTITLE_LANGUAGE_KEY: &str = "preferred_subtitle_language";
const SECONDARY_SUBTITLE_LANGUAGE_KEY: &str = "secondary_preferred_subtitle_language";
const SUBTITLE_STRIP_SDH_KEY: &str = "subtitle_strip_sdh";
const SUBTITLE_USE_FORCED_KEY: &str = "subtitle_use_forced_subtitles";
const SUBTITLE_SHOW_ONLY_PREFERRED_KEY: &str = "subtitle_show_only_preferred_languages";

/// `normalizeLanguageCode` for a stored subtitle preference; the option values stay as they are.
fn normalize_subtitle_preference(value: Option<&str>) -> Option<String> {
    use nuvio_player::languages::{normalize_language_code, subtitle_option};
    let value = value?.trim();
    if [
        subtitle_option::NONE,
        subtitle_option::DEVICE,
        subtitle_option::FORCED,
    ]
    .iter()
    .any(|option| value.eq_ignore_ascii_case(option))
    {
        return Some(value.to_ascii_lowercase());
    }
    normalize_language_code(value)
}

pub(crate) fn load_subtitle_settings(state: &ApiState) -> Result<SubtitleSettings, String> {
    let read = |key| state.get_setting(key).map_err(error);
    let boolean = |key, default: bool| -> Result<bool, String> {
        Ok(read(key)?.and_then(|value| value.parse().ok()).unwrap_or(default))
    };
    let preferred = normalize_subtitle_preference(read(PREFERRED_SUBTITLE_LANGUAGE_KEY)?.as_deref())
        .unwrap_or_else(|| nuvio_player::languages::subtitle_option::NONE.into());
    let secondary = normalize_subtitle_preference(read(SECONDARY_SUBTITLE_LANGUAGE_KEY)?.as_deref());
    let has_preferred_language = nuvio_player::languages::has_preferred_subtitle_language(
        &preferred,
        secondary.as_deref(),
        &nuvio_platform::device_language_tags(),
    );
    Ok(SubtitleSettings {
        preferred_language: preferred,
        secondary_language: secondary,
        strip_sdh: boolean(SUBTITLE_STRIP_SDH_KEY, false)?,
        use_forced_subtitles: boolean(SUBTITLE_USE_FORCED_KEY, true)?,
        show_only_preferred_languages: boolean(SUBTITLE_SHOW_ONLY_PREFERRED_KEY, false)?,
        has_preferred_language,
    })
}

#[tauri::command]
pub async fn subtitle_settings_get(state: ActiveApi) -> Result<SubtitleSettings, String> {
    load_subtitle_settings(&state)
}

/// Saves the subtitle rows. Like `clearShowOnlyPreferredWithoutLanguage`, "Show Only Preferred
/// Languages" turns off when no preferred language is left.
#[tauri::command]
pub async fn subtitle_settings_set(
    state: ActiveApi,
    settings: SubtitleSettings,
) -> Result<SubtitleSettings, String> {
    let preferred = normalize_subtitle_preference(Some(&settings.preferred_language))
        .unwrap_or_else(|| nuvio_player::languages::subtitle_option::NONE.into());
    let secondary = normalize_subtitle_preference(settings.secondary_language.as_deref());
    let has_preferred = nuvio_player::languages::has_preferred_subtitle_language(
        &preferred,
        secondary.as_deref(),
        &nuvio_platform::device_language_tags(),
    );
    state
        .set_setting(PREFERRED_SUBTITLE_LANGUAGE_KEY, &preferred)
        .and_then(|()| match &secondary {
            Some(language) => state.set_setting(SECONDARY_SUBTITLE_LANGUAGE_KEY, language),
            None => state.remove_setting(SECONDARY_SUBTITLE_LANGUAGE_KEY),
        })
        .and_then(|()| state.set_setting(SUBTITLE_STRIP_SDH_KEY, &settings.strip_sdh.to_string()))
        .and_then(|()| {
            state.set_setting(
                SUBTITLE_USE_FORCED_KEY,
                &settings.use_forced_subtitles.to_string(),
            )
        })
        .and_then(|()| {
            state.set_setting(
                SUBTITLE_SHOW_ONLY_PREFERRED_KEY,
                &(settings.show_only_preferred_languages && has_preferred).to_string(),
            )
        })
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    load_subtitle_settings(&state)
}

/// The rows of `PlaybackAudioSettings` (`PlayerSettingsRepository`: `preferredAudioLanguage`,
/// `secondaryPreferredAudioLanguage`, `rememberAudioDelayPerDevice`, `downmixEnabled`,
/// `audioOutputChannels`, `maintainOriginalAudioOnDownmix`). Stored per profile under the upstream
/// keys and synced in `player_settings`. On desktop upstream only stores the last four
/// (`rememberAudioOutputKey` is `null` and the downmix runs in the Android FFmpeg decoder), so the
/// port stores them too. `decoder_priority` is read only: the Downmix rows are enabled with "Prefer
/// app decoders" (2), as `PlaybackAudioSettings.downmixAvailable`.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSettings {
    pub preferred_language: String,
    #[serde(default)]
    pub secondary_language: Option<String>,
    #[serde(default = "default_true")]
    pub remember_audio_delay_per_device: bool,
    #[serde(default)]
    pub downmix_enabled: bool,
    #[serde(default = "default_audio_output_channels")]
    pub audio_output_channels: String,
    #[serde(default = "default_true")]
    pub maintain_original_audio_on_downmix: bool,
    #[serde(default = "default_decoder_priority")]
    pub decoder_priority: i32,
}

impl AudioSettings {
    /// The given languages with every other row at its upstream default.
    pub fn with_languages(preferred_language: String, secondary_language: Option<String>) -> Self {
        Self {
            preferred_language,
            secondary_language,
            remember_audio_delay_per_device: true,
            downmix_enabled: false,
            audio_output_channels: default_audio_output_channels(),
            maintain_original_audio_on_downmix: true,
            decoder_priority: default_decoder_priority(),
        }
    }
}

fn default_true() -> bool {
    true
}

/// `AudioOutputChannels.default` (`CHANNELS_2_0`).
fn default_audio_output_channels() -> String {
    "2.0".into()
}

fn default_decoder_priority() -> i32 {
    1
}

/// `AudioOutputChannels.entries` setting values.
const AUDIO_OUTPUT_CHANNELS: [&str; 10] = [
    "2.0", "2.1", "3.0", "3.1", "4.0", "4.1", "5.0", "5.1", "7.0", "7.1",
];

const PREFERRED_AUDIO_LANGUAGE_KEY: &str = "preferred_audio_language";
const SECONDARY_AUDIO_LANGUAGE_KEY: &str = "secondary_preferred_audio_language";
const REMEMBER_AUDIO_DELAY_KEY: &str = "remember_audio_delay_per_device";
const DOWNMIX_ENABLED_KEY: &str = "downmix_enabled";
const AUDIO_OUTPUT_CHANNELS_KEY: &str = "audio_output_channels";
const MAINTAIN_DOWNMIX_VOLUME_KEY: &str = "maintain_original_audio_on_downmix";

/// `AudioOutputChannels.fromSettingValue`: unknown values fall back to the default.
fn audio_output_channels(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|value| AUDIO_OUTPUT_CHANNELS.contains(value))
        .map_or_else(default_audio_output_channels, str::to_string)
}

fn normalize_audio_preference(value: Option<&str>) -> Option<String> {
    use nuvio_player::languages::{audio_option, normalize_language_code};
    let value = value?.trim();
    if [
        audio_option::DEFAULT,
        audio_option::DEVICE,
        audio_option::ORIGINAL,
    ]
    .iter()
    .any(|option| value.eq_ignore_ascii_case(option))
    {
        return Some(value.to_ascii_lowercase());
    }
    normalize_language_code(value)
}

pub(crate) fn load_audio_settings(state: &ApiState) -> Result<AudioSettings, String> {
    let read = |key| state.get_setting(key).map_err(error);
    let preferred = normalize_audio_preference(read(PREFERRED_AUDIO_LANGUAGE_KEY)?.as_deref())
        .unwrap_or_else(|| nuvio_player::languages::audio_option::DEVICE.into());
    let secondary = normalize_audio_preference(read(SECONDARY_AUDIO_LANGUAGE_KEY)?.as_deref());
    let flag = |key, default: bool| -> Result<bool, String> {
        Ok(read(key)?
            .and_then(|value| value.trim().parse::<bool>().ok())
            .unwrap_or(default))
    };
    Ok(AudioSettings {
        preferred_language: preferred,
        secondary_language: secondary,
        remember_audio_delay_per_device: flag(REMEMBER_AUDIO_DELAY_KEY, true)?,
        downmix_enabled: flag(DOWNMIX_ENABLED_KEY, false)?,
        audio_output_channels: audio_output_channels(read(AUDIO_OUTPUT_CHANNELS_KEY)?.as_deref()),
        maintain_original_audio_on_downmix: flag(MAINTAIN_DOWNMIX_VOLUME_KEY, true)?,
        decoder_priority: read("decoder_priority")?
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or_else(default_decoder_priority),
    })
}

#[tauri::command]
pub async fn audio_settings_get(state: ActiveApi) -> Result<AudioSettings, String> {
    load_audio_settings(&state)
}

#[tauri::command]
pub async fn audio_settings_set(state: ActiveApi, settings: AudioSettings) -> Result<AudioSettings, String> {
    let preferred = normalize_audio_preference(Some(&settings.preferred_language))
        .unwrap_or_else(|| nuvio_player::languages::audio_option::DEVICE.into());
    let secondary = normalize_audio_preference(settings.secondary_language.as_deref());
    // The setters of `PlayerSettingsRepository` save a key only when its value changes.
    let current = load_audio_settings(&state)?;
    let flag = |value: bool| if value { "true" } else { "false" };
    let channels = audio_output_channels(Some(&settings.audio_output_channels));
    let mut changes: Vec<(&str, &str)> = Vec::new();
    if settings.remember_audio_delay_per_device != current.remember_audio_delay_per_device {
        changes.push((
            REMEMBER_AUDIO_DELAY_KEY,
            flag(settings.remember_audio_delay_per_device),
        ));
    }
    if settings.downmix_enabled != current.downmix_enabled {
        changes.push((DOWNMIX_ENABLED_KEY, flag(settings.downmix_enabled)));
    }
    if channels != current.audio_output_channels {
        changes.push((AUDIO_OUTPUT_CHANNELS_KEY, &channels));
    }
    if settings.maintain_original_audio_on_downmix != current.maintain_original_audio_on_downmix {
        changes.push((
            MAINTAIN_DOWNMIX_VOLUME_KEY,
            flag(settings.maintain_original_audio_on_downmix),
        ));
    }
    state
        .set_setting(PREFERRED_AUDIO_LANGUAGE_KEY, &preferred)
        .and_then(|()| match &secondary {
            Some(language) => state.set_setting(SECONDARY_AUDIO_LANGUAGE_KEY, language),
            None => state.remove_setting(SECONDARY_AUDIO_LANGUAGE_KEY),
        })
        .and_then(|()| {
            changes
                .iter()
                .try_for_each(|(key, value)| state.set_setting(key, value))
        })
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    load_audio_settings(&state)
}

const AUTO_PLAY_NEXT_EPISODE_KEY: &str = "stream_auto_play_next_episode_enabled";
const AUTO_PLAY_NEXT_EPISODE_FALLBACK_KEY: &str = "stream_auto_play_next_episode_fallback_enabled";
const STILL_WATCHING_ENABLED_KEY: &str = "still_watching_enabled";
const STILL_WATCHING_THRESHOLD_KEY: &str = "still_watching_episode_threshold";
const PRELOAD_NEXT_EPISODE_KEY: &str = "preload_next_episode_sources";
const NEXT_EPISODE_THRESHOLD_MODE_KEY: &str = "next_episode_threshold_mode";
const NEXT_EPISODE_THRESHOLD_PERCENT_KEY: &str = "next_episode_threshold_percent_v2";
const NEXT_EPISODE_THRESHOLD_MINUTES_KEY: &str = "next_episode_threshold_minutes_before_end_v2";

pub(crate) fn load_up_next_settings(
    state: &ApiState,
) -> Result<nuvio_player::next_episode::UpNextSettings, String> {
    use nuvio_player::next_episode::{NextEpisodeThresholdMode, UpNextSettings};
    let defaults = UpNextSettings::default();
    let read = |key| state.get_setting(key).map_err(error);
    let boolean = |key, default: bool| -> Result<bool, String> {
        Ok(read(key)?.and_then(|v| v.trim().parse().ok()).unwrap_or(default))
    };
    let integer = |key, default: i32| -> Result<i32, String> {
        Ok(read(key)?.and_then(|v| v.trim().parse().ok()).unwrap_or(default))
    };
    let float = |key, default: f32| -> Result<f32, String> {
        Ok(read(key)?.and_then(|v| v.trim().parse().ok()).unwrap_or(default))
    };
    Ok(UpNextSettings {
        auto_play_next_episode_enabled: boolean(
            AUTO_PLAY_NEXT_EPISODE_KEY,
            defaults.auto_play_next_episode_enabled,
        )?,
        auto_play_next_episode_fallback_enabled: boolean(
            AUTO_PLAY_NEXT_EPISODE_FALLBACK_KEY,
            defaults.auto_play_next_episode_fallback_enabled,
        )?,
        still_watching_enabled: boolean(STILL_WATCHING_ENABLED_KEY, defaults.still_watching_enabled)?,
        still_watching_episode_threshold: integer(
            STILL_WATCHING_THRESHOLD_KEY,
            defaults.still_watching_episode_threshold,
        )?,
        preload_next_episode_sources: boolean(
            PRELOAD_NEXT_EPISODE_KEY,
            defaults.preload_next_episode_sources,
        )?,
        threshold_mode: read(NEXT_EPISODE_THRESHOLD_MODE_KEY)?
            .as_deref()
            .map(NextEpisodeThresholdMode::parse)
            .unwrap_or(defaults.threshold_mode),
        threshold_percent: float(NEXT_EPISODE_THRESHOLD_PERCENT_KEY, defaults.threshold_percent)?,
        threshold_minutes_before_end: float(
            NEXT_EPISODE_THRESHOLD_MINUTES_KEY,
            defaults.threshold_minutes_before_end,
        )?,
    }
    .clamped())
}

#[tauri::command]
pub async fn up_next_settings_get(
    state: ActiveApi,
) -> Result<nuvio_player::next_episode::UpNextSettings, String> {
    load_up_next_settings(&state)
}

#[tauri::command]
pub async fn up_next_settings_set(
    state: ActiveApi,
    settings: nuvio_player::next_episode::UpNextSettings,
) -> Result<nuvio_player::next_episode::UpNextSettings, String> {
    let settings = settings.clamped();
    state
        .set_setting(
            AUTO_PLAY_NEXT_EPISODE_KEY,
            &settings.auto_play_next_episode_enabled.to_string(),
        )
        .and_then(|()| {
            state.set_setting(
                AUTO_PLAY_NEXT_EPISODE_FALLBACK_KEY,
                &settings.auto_play_next_episode_fallback_enabled.to_string(),
            )
        })
        .and_then(|()| {
            state.set_setting(
                STILL_WATCHING_ENABLED_KEY,
                &settings.still_watching_enabled.to_string(),
            )
        })
        .and_then(|()| {
            state.set_setting(
                STILL_WATCHING_THRESHOLD_KEY,
                &settings.still_watching_episode_threshold.to_string(),
            )
        })
        .and_then(|()| {
            state.set_setting(
                PRELOAD_NEXT_EPISODE_KEY,
                &settings.preload_next_episode_sources.to_string(),
            )
        })
        .and_then(|()| state.set_setting(NEXT_EPISODE_THRESHOLD_MODE_KEY, settings.threshold_mode.as_str()))
        .and_then(|()| {
            state.set_setting(
                NEXT_EPISODE_THRESHOLD_PERCENT_KEY,
                &settings.threshold_percent.to_string(),
            )
        })
        .and_then(|()| {
            state.set_setting(
                NEXT_EPISODE_THRESHOLD_MINUTES_KEY,
                &settings.threshold_minutes_before_end.to_string(),
            )
        })
        .map_err(error)?;
    state.notify(Change::ProfileSettings);
    load_up_next_settings(&state)
}

// ---------------------------------------------------------------- stream auto-play

/// `PlayerSettingsRepository` stream selection and auto-play fields; a legacy timeout is
/// migrated on load like `loadFromDisk`.
pub(crate) fn load_stream_auto_play_settings(
    state: &ApiState,
) -> Result<nuvio_core::stream_auto_play::StreamAutoPlaySettings, String> {
    let (settings, migrations) = nuvio_core::stream_auto_play::StreamAutoPlaySettings::load(|key| {
        state.get_setting(key).ok().flatten()
    });
    for (key, value) in migrations {
        state.set_setting(key, &value).map_err(error)?;
    }
    Ok(settings)
}

#[tauri::command]
pub async fn stream_auto_play_settings_get(
    state: ActiveApi,
) -> Result<nuvio_core::stream_auto_play::StreamAutoPlaySettings, String> {
    load_stream_auto_play_settings(&state)
}

#[tauri::command]
pub async fn stream_auto_play_settings_set(
    state: ActiveApi,
    settings: nuvio_core::stream_auto_play::StreamAutoPlaySettings,
) -> Result<nuvio_core::stream_auto_play::StreamAutoPlaySettings, String> {
    let current = load_stream_auto_play_settings(&state)?;
    let writes = settings.writes(&current);
    if !writes.is_empty() {
        for (key, value) in writes {
            state.set_setting(key, &value).map_err(error)?;
        }
        state.notify(Change::ProfileSettings);
    }
    load_stream_auto_play_settings(&state)
}

#[tauri::command]
pub fn stream_auto_play_regex_valid(pattern: String) -> bool {
    nuvio_core::stream_auto_play::is_valid_regex(&pattern)
}

const CHAPTERS_ENABLED_KEY: &str = "android_exo_chapters_enabled";
const CHAPTER_TITLE_ENABLED_KEY: &str = "chapter_title_enabled";
const SKIP_INTRO_ENABLED_KEY: &str = "skip_intro_enabled";
const AUTO_SKIP_SEGMENT_TYPES_KEY: &str = "auto_skip_segment_types";
/// Legacy flag read only when `auto_skip_segment_types` was never stored.
const AUTO_SKIP_MOVIE_CREDITS_KEY: &str = "auto_skip_movie_credits";
const ANIME_SKIP_ENABLED_KEY: &str = "animeskip_enabled";
pub(crate) const ANIME_SKIP_CLIENT_ID_KEY: &str = "animeskip_client_id";
const INTRO_SUBMIT_ENABLED_KEY: &str = "intro_submit_enabled";
pub(crate) const INTRODB_API_KEY_KEY: &str = "introdb_api_key";

pub(crate) fn introdb_base_url() -> Option<String> {
    crate::build_env::runtime_override("INTRODB_API_URL")
        .or_else(|| crate::build_env::runtime_override("INTRODB_BASE_URL"))
        .or_else(|| option_env!("INTRODB_API_URL").map(ToString::to_string))
        .or_else(|| option_env!("INTRODB_BASE_URL").map(ToString::to_string))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `PlayerSettingsRepository.loadFromDisk` (`PlayerSettingsRepository.kt:525-528`): the stored
/// set (an empty value is the empty set); when nothing was stored yet, the legacy
/// `auto_skip_movie_credits` flag.
fn auto_skip_segment_types(
    stored: Option<&str>,
    legacy_movie_credits: bool,
) -> Vec<nuvio_player::skip_intro::AutoSkipSegmentType> {
    use nuvio_player::skip_intro::{AutoSkipSegmentType, SkipSegmentsSettings};
    match stored {
        Some(stored) => SkipSegmentsSettings::decode_auto_skip_csv(Some(stored)),
        None if legacy_movie_credits => vec![AutoSkipSegmentType::MovieCredits],
        None => Vec::new(),
    }
}

/// Whether two selections differ as sets (the order a selection is stored in does not matter).
fn auto_skip_selection_changed(
    previous: &[nuvio_player::skip_intro::AutoSkipSegmentType],
    next: &[nuvio_player::skip_intro::AutoSkipSegmentType],
) -> bool {
    let previous: HashSet<_> = previous.iter().collect();
    let next: HashSet<_> = next.iter().collect();
    previous != next
}

pub(crate) fn load_skip_segments_settings(
    state: &ApiState,
) -> Result<nuvio_player::skip_intro::SkipSegmentsSettings, String> {
    use nuvio_player::skip_intro::SkipSegmentsSettings;
    let defaults = SkipSegmentsSettings::default();
    let enabled = state
        .get_setting(SKIP_INTRO_ENABLED_KEY)
        .map_err(error)?
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(defaults.skip_intro_enabled);
    let flag = |key: &str| -> Result<bool, String> {
        Ok(state
            .get_setting(key)
            .map_err(error)?
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(false))
    };
    let types = auto_skip_segment_types(
        state
            .get_setting(AUTO_SKIP_SEGMENT_TYPES_KEY)
            .map_err(error)?
            .as_deref(),
        flag(AUTO_SKIP_MOVIE_CREDITS_KEY)?,
    );
    let text = |key: &str| -> Result<String, String> {
        Ok(state.get_setting(key).map_err(error)?.unwrap_or_default())
    };
    Ok(SkipSegmentsSettings {
        skip_intro_enabled: enabled,
        auto_skip_segment_types: types,
        anime_skip_enabled: flag(ANIME_SKIP_ENABLED_KEY)?,
        anime_skip_client_id: text(ANIME_SKIP_CLIENT_ID_KEY)?,
        intro_submit_enabled: flag(INTRO_SUBMIT_ENABLED_KEY)?,
        intro_db_api_key: text(INTRODB_API_KEY_KEY)?,
    })
}

#[tauri::command]
pub async fn skip_segments_settings_get(
    state: ActiveApi,
) -> Result<nuvio_player::skip_intro::SkipSegmentsSettings, String> {
    load_skip_segments_settings(&state)
}

#[tauri::command]
pub async fn skip_segments_settings_set(
    state: ActiveApi,
    settings: nuvio_player::skip_intro::SkipSegmentsSettings,
) -> Result<nuvio_player::skip_intro::SkipSegmentsSettings, String> {
    use nuvio_player::skip_intro::SkipSegmentsSettings;
    let previous = load_skip_segments_settings(&state)?;
    let credentials_changed = previous.anime_skip_client_id.trim() != settings.anime_skip_client_id.trim()
        || previous.intro_db_api_key.trim() != settings.intro_db_api_key.trim();
    let csv = SkipSegmentsSettings::encode_auto_skip_csv(&settings.auto_skip_segment_types);
    // `setAutoSkipSegmentEnabled` stores the whole set, empty included, only when it changes.
    let types_changed = auto_skip_selection_changed(
        &previous.auto_skip_segment_types,
        &settings.auto_skip_segment_types,
    );
    state
        .set_setting(SKIP_INTRO_ENABLED_KEY, &settings.skip_intro_enabled.to_string())
        .and_then(|()| {
            if types_changed {
                state.set_setting(AUTO_SKIP_SEGMENT_TYPES_KEY, &csv)
            } else {
                Ok(())
            }
        })
        .and_then(|()| state.set_setting(ANIME_SKIP_ENABLED_KEY, &settings.anime_skip_enabled.to_string()))
        .and_then(|()| state.set_setting(ANIME_SKIP_CLIENT_ID_KEY, settings.anime_skip_client_id.trim()))
        .and_then(|()| {
            state.set_setting(
                INTRO_SUBMIT_ENABLED_KEY,
                &settings.intro_submit_enabled.to_string(),
            )
        })
        .and_then(|()| state.set_setting(INTRODB_API_KEY_KEY, settings.intro_db_api_key.trim()))
        .map_err(error)?;
    if credentials_changed {
        state.notify(Change::ProviderCredentials);
    }
    state.notify(Change::ProfileSettings);
    load_skip_segments_settings(&state)
}

/// `AutoSyncPreferencesRepository` (local, per profile; not part of the synced settings).
#[tauri::command]
pub async fn autosync_settings_get(state: ActiveApi) -> Result<nuvio_player::autosync::Preferences, String> {
    load_autosync_preferences(&state)
}

/// Saves the AutoSync switches; an unknown tolerance keeps the stored one, as upstream.
#[tauri::command]
pub async fn autosync_settings_set(
    app: tauri::AppHandle,
    state: ActiveApi,
    preferences: nuvio_player::autosync::Preferences,
) -> Result<nuvio_player::autosync::Preferences, String> {
    use nuvio_player::autosync::Preferences;
    let current = load_autosync_preferences(&state)?;
    let tolerance = if Preferences::TOLERANCE_OPTIONS_MS.contains(&preferences.tolerance_ms) {
        preferences.tolerance_ms
    } else {
        current.tolerance_ms
    };
    state
        .set_setting(Preferences::ENABLED_KEY, &preferences.enabled.to_string())
        .and_then(|()| state.set_setting(Preferences::AGGRESSIVE_KEY, &preferences.aggressive.to_string()))
        .and_then(|()| state.set_setting(Preferences::TOLERANCE_KEY, &tolerance.to_string()))
        .map_err(error)?;
    let next = load_autosync_preferences(&state)?;
    use tauri::Manager;
    app.state::<crate::audiosync::AudioSyncShell>()
        .set_auto_sync_enabled(next.enabled);
    Ok(next)
}

pub(crate) fn load_autosync_preferences(
    state: &ApiState,
) -> Result<nuvio_player::autosync::Preferences, String> {
    use nuvio_player::autosync::Preferences;
    let read = |key| state.get_setting(key).map_err(error);
    Ok(Preferences::from_stored(
        read(Preferences::ENABLED_KEY)?.as_deref(),
        read(Preferences::AGGRESSIVE_KEY)?.as_deref(),
        read(Preferences::TOLERANCE_KEY)?.as_deref(),
    ))
}

pub(crate) fn load_meta_screen_settings(state: &ApiState) -> Result<MetaScreenSettings, String> {
    let stored = state.get_setting(meta_screen::STORAGE_KEY).map_err(error)?;
    let settings = MetaScreenSettings::decode(stored.as_deref());
    let encoded = settings.encode();
    if stored.as_deref() != Some(encoded.as_str()) {
        state
            .set_setting(meta_screen::STORAGE_KEY, &encoded)
            .map_err(error)?;
    }
    Ok(settings)
}

fn current_appearance_tokens(state: &ApiState, access: &MemberAccess) -> Result<ThemeTokens, String> {
    let selected_theme = state
        .get_setting("theme.key")
        .map_err(error)?
        .as_deref()
        .and_then(nuvio_core::theme::AppTheme::from_key);
    let theme = resolve_app_theme(selected_theme, access);
    let amoled = state.get_setting("theme.amoled").map_err(error)?.as_deref() == Some("true");
    let custom = nuvio_core::theme::CustomThemeColors::decode(
        state.get_setting("theme.custom").map_err(error)?.as_deref(),
    );
    let custom = resolve_custom_theme_colors(custom, access.tier);
    let nav_bar_style =
        NavBarStyle::from_key(state.get_setting(NAV_BAR_STYLE_KEY).map_err(error)?.as_deref());
    let nav_bar_glow = state.get_setting(NAV_BAR_GLOW_KEY).map_err(error)?.as_deref() != Some("false");
    let navigation_layout = nuvio_core::settings::DesktopNavigationLayout::from_name(
        state
            .get_setting(NAVIGATION_LAYOUT_KEY)
            .map_err(error)?
            .as_deref(),
    );
    let poster_style =
        PosterCardStyle::decode(state.get_setting(POSTER_STYLE_KEY).map_err(error)?.as_deref());
    let palette = nuvio_core::theme::palette_for(theme, &custom);
    let themes = available_app_themes(access);
    Ok(ThemeTokens {
        theme: theme.key().to_string(),
        amoled,
        themes: themes
            .into_iter()
            .map(|theme| {
                let chip = nuvio_core::theme::palette_for(theme, &custom);
                ThemeOption {
                    key: theme.key().to_string(),
                    label: theme.label().to_string(),
                    gradient: chip
                        .accent_gradient
                        .iter()
                        .map(|color| color.to_css_hex())
                        .collect(),
                    on_accent: chip.on_secondary.to_css_hex(),
                    focus_ring: chip.focus_ring.to_css_hex(),
                }
            })
            .collect(),
        nav_bar_style: nav_bar_style.key().to_string(),
        nav_bar_glow,
        navigation_layout: navigation_layout.name().to_string(),
        poster_style,
        custom_theme_colors: custom.encode(),
        variables: palette
            .css_variables(amoled)
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    })
}

/// Fetches and aligns per-episode IMDb ratings (`ImdbEpisodeRatingsRepository`).
#[tauri::command]
pub async fn episode_ratings_fetch(
    state: ActiveApi,
    _imdb_id: Option<String>,
    tmdb_id: Option<i64>,
    episodes: Vec<nuvio_metadata::episode_ratings::AddonEpisodeAirDate>,
) -> std::collections::BTreeMap<String, f64> {
    let read_env = |key: &str, compiled: Option<&str>| {
        crate::build_env::runtime_override(key)
            .or_else(|| compiled.map(ToString::to_string))
            .unwrap_or_default()
    };
    // 9490c37aa: load episode ratings straight from SeriesGraph (no Tapframe fallback).
    let tapframe = String::new();
    let seriesgraph = {
        let primary = read_env(
            "IMDB_RATINGS_API_BASE_URL",
            option_env!("IMDB_RATINGS_API_BASE_URL"),
        );
        if primary.is_empty() {
            read_env("IMDB_RATINGS_BASE_URL", option_env!("IMDB_RATINGS_BASE_URL"))
        } else {
            primary
        }
    };
    let mut resolved_tmdb_id = tmdb_id.filter(|&v| v > 0);
    if resolved_tmdb_id.is_none()
        && let Some(imdb) = _imdb_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        let tmdb_settings = crate::tmdb::load(&state);
        let api_key = {
            let effective = tmdb_settings.effective_api_key(crate::tmdb::bundled_api_key());
            if !effective.trim().is_empty() {
                effective.to_string()
            } else {
                read_env("TMDB_API_KEY", option_env!("TMDB_API_KEY"))
            }
        };
        if !api_key.trim().is_empty() {
            resolved_tmdb_id = tokio::time::timeout(
                FETCH_TIMEOUT,
                state.tmdb.ids().ensure_tmdb_id(&api_key, imdb, "series", None),
            )
            .await
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse::<i64>().ok())
            .filter(|&v| v > 0);
        }
    }
    let today_epoch_day = nuvio_core::release_date::now_epoch_ms() / 86_400_000;
    nuvio_metadata::episode_ratings::fetch_aligned_episode_ratings(
        state.addon_client().http(),
        &tapframe,
        &seriesgraph,
        _imdb_id.as_deref(),
        resolved_tmdb_id,
        &episodes,
        today_epoch_day,
    )
    .await
}

/// Fetches parental guide content warnings for a title (`ParentalGuideRepository`).
#[tauri::command]
pub async fn parental_guide_fetch(
    state: ActiveApi,
    content_id: String,
) -> Vec<nuvio_metadata::parental_guide::ParentalWarning> {
    let base = crate::build_env::runtime_override("PARENTAL_GUIDE_API_BASE")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| nuvio_metadata::parental_guide::PARENTAL_GUIDE_BASE_URL.to_string());
    nuvio_metadata::parental_guide::fetch_parental_guide(state.addon_client().http(), &base, &content_id)
        .await
        .unwrap_or_default()
}

#[cfg(test)]
mod privacy_tests {
    use super::{
        addon_failure_summary, embedded_streams_available, meta_cache_fits, meta_cache_should_clear,
    };
    use nuvio_addons::AddonError;
    use nuvio_core::meta::{MetaDetails, MetaVideo};
    use nuvio_core::streams::StreamItem;
    use nuvio_net::NetError;

    #[test]
    fn addon_failure_summary_never_includes_urls() {
        let url = "https://addon.example/secret-token/config?auth=supersecret";
        for failure in [
            AddonError::Net(NetError::Status {
                status: 522,
                url: url.to_string(),
            }),
            AddonError::Net(NetError::Request(format!(
                "error sending request for url ({url})"
            ))),
        ] {
            let summary = addon_failure_summary(&failure);
            assert!(!summary.contains("secret"), "{summary}");
            assert!(!summary.contains("config"), "{summary}");
            assert!(!summary.contains("auth="), "{summary}");
            assert!(!summary.contains("https://"), "{summary}");
        }
    }

    #[test]
    fn meta_cache_byte_budget_clears_or_skips_oversized_entries() {
        assert!(!meta_cache_fits(32 * 1024 * 1024 + 1));
        assert!(meta_cache_fits(1024));
        assert!(meta_cache_should_clear(256, 0, 1));
        assert!(meta_cache_should_clear(1, 32 * 1024 * 1024 - 10, 11));
        assert!(!meta_cache_should_clear(1, 32 * 1024 * 1024 - 10, 10));
    }

    fn video(id: &str, season: Option<i32>, episode: Option<i32>, with_stream: bool) -> MetaVideo {
        MetaVideo {
            id: id.to_string(),
            title: "Episode".into(),
            season,
            episode,
            streams: if with_stream {
                vec![StreamItem {
                    url: Some("https://stream.invalid/embed".into()),
                    ..Default::default()
                }]
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }

    #[test]
    fn embedded_streams_availability_matches_meta_video_rules() {
        let mut meta = MetaDetails {
            id: "series-1".into(),
            kind: "series".into(),
            videos: vec![
                video("ep-1", Some(1), Some(1), true),
                video("ep-2", Some(1), Some(2), false),
                video("ep-3:part", Some(1), Some(3), true),
            ],
            ..Default::default()
        };
        assert!(!embedded_streams_available(&meta, "missing"));
        assert!(embedded_streams_available(&meta, "ep-1"));
        assert!(!embedded_streams_available(&meta, "ep-2"));
        assert!(embedded_streams_available(&meta, "series-1:1:1"));
        assert!(!embedded_streams_available(&meta, "series-1:1:2"));
        assert!(embedded_streams_available(&meta, "ep-3"));
        assert!(!embedded_streams_available(&meta, "ep-1:extra"));
        assert!(embedded_streams_available(&meta, "series-1"));
        meta.videos.clear();
        assert!(!embedded_streams_available(&meta, "series-1"));
    }
}

#[cfg(test)]
mod legacy_import_tests {
    use super::{LEGACY_IMPORT_SIGNED_IN, legacy_import_refusal};

    /// Cloud sync audit CS-02: an import must never be applied while a registered account syncs,
    /// since every imported change would be pushed over the account's data.
    #[test]
    fn legacy_import_is_refused_only_when_applying_with_a_registered_account() {
        assert_eq!(legacy_import_refusal(true, true), Some(LEGACY_IMPORT_SIGNED_IN));
        assert_eq!(legacy_import_refusal(false, true), None);
        assert_eq!(legacy_import_refusal(true, false), None);
        assert_eq!(legacy_import_refusal(false, false), None);
    }
}

#[cfg(test)]
mod auto_skip_tests {
    use super::{auto_skip_segment_types, auto_skip_selection_changed};
    use nuvio_player::skip_intro::AutoSkipSegmentType;

    /// Cloud sync audit CS-01: an empty stored selection is the empty set; only a never stored
    /// one falls back to the legacy movie-credits flag (`PlayerSettingsRepository.kt:525-528`).
    #[test]
    fn auto_skip_selection_reads_the_stored_set_or_the_legacy_flag() {
        assert_eq!(
            auto_skip_segment_types(Some("intro,recap"), true),
            vec![AutoSkipSegmentType::Intro, AutoSkipSegmentType::Recap]
        );
        assert!(auto_skip_segment_types(Some(""), true).is_empty());
        assert_eq!(
            auto_skip_segment_types(None, true),
            vec![AutoSkipSegmentType::MovieCredits]
        );
        assert!(auto_skip_segment_types(None, false).is_empty());
    }

    #[test]
    fn auto_skip_selection_change_ignores_order() {
        use AutoSkipSegmentType::{Intro, Recap};
        assert!(!auto_skip_selection_changed(&[Intro, Recap], &[Recap, Intro]));
        assert!(auto_skip_selection_changed(&[Intro], &[]));
        assert!(!auto_skip_selection_changed(&[], &[]));
    }
}

#[cfg(test)]
#[path = "stream_start_tests.rs"]
mod stream_start_tests;

/// APU-01 / APU-02 / APU-05: `AddonRepository` runtime state (`isRefreshing`, `errorMessage`,
/// `initialized`) kept by the shell and laid over `addon_list`.
#[cfg(test)]
mod stream_log_tests {
    /// The timing log names a group without the manifest or repository URL it carries.
    #[test]
    fn group_labels_drop_urls() {
        assert_eq!(
            super::log_group_label("addon:fixture.big:https://addon.example/cfg-SECRET/manifest.json"),
            "addon fixture.big"
        );
        assert_eq!(
            super::log_group_label("plugin:https://repo.example/key/manifest.json"),
            "plugin group"
        );
        assert_eq!(super::log_group_label("server:box"), "server:box");
    }
}

#[cfg(test)]
mod addon_runtime_tests {
    use super::{ApiState, PRIMARY_ADDONS_REQUIRED, announce_each_changed};
    use nuvio_core::addons::ManagedAddon;
    use nuvio_net::{HttpClient, ImageCache, NetConfig};
    use nuvio_storage::Database;
    use std::sync::Arc;

    const URL: &str = "https://addon.invalid/manifest.json";

    fn state(root: &std::path::Path) -> ApiState {
        let database = Arc::new(Database::open(&root.join("nuvio.db")).unwrap());
        let http = HttpClient::new(NetConfig::default()).unwrap();
        let images = ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        let api = ApiState::new(database, http, images);
        api.repository()
            .replace_all(&[ManagedAddon::pending(URL, true)])
            .unwrap();
        api
    }

    /// TST-16: after the first sign-in every pulled addon is pending. Each manifest is announced
    /// as soon as it is stored, so Home shows the fast addon's catalogs while a slow (or dead)
    /// addon still answers; announcing once after all left Home empty until the slowest one.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn each_pulled_manifest_is_announced_as_it_arrives() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buffer = [0u8; 2048];
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                    let slow = request.contains("/slow/");
                    if slow {
                        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
                    }
                    let id = if slow { "fixture.slow" } else { "fixture.fast" };
                    let body = format!(
                        r#"{{"id":"{id}","version":"1.0.0","name":"{id}","resources":["stream"],"types":["movie"],"catalogs":[]}}"#
                    );
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let urls = [
            format!("{base}/slow/manifest.json"),
            format!("{base}/fast/manifest.json"),
        ];
        api.repository()
            .replace_all(
                &urls
                    .iter()
                    .map(|url| ManagedAddon::pending(url.clone(), true))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let started = std::time::Instant::now();
        let mut announced = Vec::new();
        announce_each_changed(
            urls.iter().map(|url| {
                let api = &api;
                async move {
                    api.repository()
                        .reload(&api.client, url, false)
                        .await
                        .map(|_| Some(true))
                        .map_err(|error| error.to_string())
                }
            }),
            || announced.push(started.elapsed()),
        )
        .await;
        assert_eq!(announced.len(), 2, "{announced:?}");
        assert!(
            announced[0] < std::time::Duration::from_millis(700),
            "{announced:?}"
        );
        assert!(
            announced[1] >= std::time::Duration::from_millis(1_400),
            "{announced:?}"
        );
    }

    #[test]
    fn refresh_state_and_error_are_laid_over_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let job = api.begin_addon_refresh(1, URL).unwrap();
        // `AddonRefreshJobs.start`: a second refresh of the same URL is dropped.
        assert!(api.begin_addon_refresh(1, URL).is_none());
        let listed = api.addon_list().unwrap();
        assert!(listed[0].is_refreshing);
        assert_eq!(listed[0].error_message, None);

        assert!(api.finish_addon_refresh(1, URL, job, Some("HTTP 500".into())));
        let listed = api.addon_list().unwrap();
        assert!(!listed[0].is_refreshing);
        assert_eq!(listed[0].error_message.as_deref(), Some("HTTP 500"));

        // `markRefreshing` clears the previous error; a success leaves none.
        let job = api.begin_addon_refresh(1, URL).unwrap();
        assert_eq!(api.addon_list().unwrap()[0].error_message, None);
        assert!(api.finish_addon_refresh(1, URL, job, None));
        assert_eq!(api.addon_list().unwrap()[0].error_message, None);
    }

    #[test]
    fn a_profile_change_drops_the_state_and_initializes_again() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        assert!(api.mark_addons_initialized());
        assert!(!api.mark_addons_initialized());
        let job = api.begin_addon_refresh(1, URL).unwrap();

        api.set_profile(2, 2);
        // The job of the previous profile no longer applies (`activeRefreshJobs.cancelAll`).
        assert!(!api.finish_addon_refresh(1, URL, job, Some("late".into())));
        assert!(api.mark_addons_initialized());

        api.set_profile(1, 1);
        assert!(api.mark_addons_initialized());
        let listed = api.addon_list().unwrap();
        assert!(!listed[0].is_refreshing);
        assert_eq!(listed[0].error_message, None);
    }

    #[test]
    fn a_secondary_profile_using_the_primary_addons_is_refused_with_the_i18n_key() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        api.set_profile(2, 1);
        assert_eq!(api.ensure_own_addons(), Err(PRIMARY_ADDONS_REQUIRED.to_string()));
        assert_eq!(PRIMARY_ADDONS_REQUIRED, "profile_primary_addons_required");
        // It still reads the primary profile's list.
        assert_eq!(api.addon_list().unwrap().len(), 1);
    }
}

/// RDET-01: `CachedMetaEntry.metaScreenMeta`, the enriched details page kept per `kind:id` and
/// settings fingerprint, read back with `withUnreleasedFilter`.
#[cfg(test)]
mod meta_screen_cache_tests {
    use super::ApiState;
    use nuvio_core::home_catalog::HomeCatalogSettings;
    use nuvio_core::meta::{MetaDetails, MetaPreview, MoreLikeThisSource};
    use nuvio_net::{HttpClient, ImageCache, NetConfig};
    use nuvio_storage::Database;
    use std::sync::Arc;

    fn state(root: &std::path::Path) -> ApiState {
        let database = Arc::new(Database::open(&root.join("nuvio.db")).unwrap());
        let http = HttpClient::new(NetConfig::default()).unwrap();
        let images = ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        ApiState::new(database, http, images)
    }

    fn screen_meta() -> MetaDetails {
        MetaDetails {
            id: "tt1".into(),
            kind: "movie".into(),
            name: "Invented".into(),
            more_like_this: vec![MetaPreview {
                id: "tt2".into(),
                kind: "movie".into(),
                name: "Upcoming".into(),
                raw_release_date: Some("2999-01-01".into()),
                ..MetaPreview::default()
            }],
            more_like_this_source: Some(MoreLikeThisSource::Trakt),
            ..MetaDetails::default()
        }
    }

    #[test]
    fn the_enriched_page_comes_back_only_under_the_same_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        api.cache_meta_screen("movie", "tt1", 7, &screen_meta());
        let cached = api.cached_meta_screen("movie", "tt1", 7).expect("cached");
        assert_eq!(cached.more_like_this.len(), 1);
        assert_eq!(cached.more_like_this_source, Some(MoreLikeThisSource::Trakt));
        // Another More Like This source, Trakt connection, TMDB or MDBList setting: enrich again.
        assert!(api.cached_meta_screen("movie", "tt1", 8).is_none());
        assert!(api.cached_meta_screen("series", "tt1", 7).is_none());
    }

    /// KEY-03 / KEY-04: a title whose own id is not an IMDb id uses the one its meta names for the
    /// skip segments and the parental guide.
    #[tokio::test]
    async fn the_playing_meta_gives_an_anime_title_its_imdb_id() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let meta = |id: &str, imdb_id: &str| MetaDetails {
            id: id.into(),
            kind: "series".into(),
            imdb_id: Some(imdb_id.into()),
            ..MetaDetails::default()
        };
        api.cache_meta("series", "kitsu:7", &meta("kitsu:7", "tt0112159"));
        // A meta answered under another id is not this title's (`takeIf { it.id == parentMetaId }`).
        api.cache_meta("series", "mal:9", &meta("tt5", "tt5"));

        let from_content = |parent: &'static str, video: &'static str| {
            crate::skip_segments::imdb_from_content(&api, "series", parent, video, Some(1), Some(3))
        };
        assert_eq!(
            from_content("kitsu:7", "kitsu:7:3").await.as_deref(),
            Some("tt0112159")
        );
        assert_eq!(from_content("mal:9", "mal:9:3").await, None);
        assert_eq!(
            from_content("tt0112159", "kitsu:7:3").await.as_deref(),
            Some("tt0112159")
        );

        let guide = |parent: &'static str, video: &'static str| {
            super::parental_guide_imdb_id(&api, "series", parent, video)
        };
        assert_eq!(
            guide("tt0112159", "tt0112159:1:3").await.as_deref(),
            Some("tt0112159")
        );
        assert_eq!(
            guide("tmdb:4", "tt0112159:1:3").await.as_deref(),
            Some("tt0112159")
        );
        assert_eq!(guide("kitsu:7", "kitsu:7:3").await.as_deref(), Some("tt0112159"));
        assert_eq!(guide("mal:9", "mal:9:3").await, None);
    }

    #[test]
    fn hide_unreleased_applies_when_read_and_a_profile_change_drops_the_pages() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        api.cache_meta_screen("movie", "tt1", 7, &screen_meta());
        let settings = HomeCatalogSettings {
            hide_unreleased_content: true,
            ..HomeCatalogSettings::default()
        };
        api.set_setting("home_catalog_settings", &settings.encode())
            .unwrap();
        let hidden = api.cached_meta_screen("movie", "tt1", 7).expect("cached");
        assert!(hidden.more_like_this.is_empty());
        assert_eq!(hidden.more_like_this_source, None);
        // The stored page keeps the unreleased title for when the setting is turned off.
        api.set_setting("home_catalog_settings", &HomeCatalogSettings::default().encode())
            .unwrap();
        assert_eq!(
            api.cached_meta_screen("movie", "tt1", 7)
                .unwrap()
                .more_like_this
                .len(),
            1
        );

        api.set_profile(2, 2);
        api.set_profile(1, 1);
        assert!(api.cached_meta_screen("movie", "tt1", 7).is_none());
    }
}

#[cfg(test)]
mod community_endpoint_tests {
    use super::{
        COMMUNITY_CONTRIBUTIONS_URL, COMMUNITY_DONATIONS_BASE_URL, COMMUNITY_SUPPORTERS_WALL_URL,
        is_community_endpoint,
    };

    /// SEC-04: `community_http_get` only reaches the Supporters & Contributors endpoints.
    #[test]
    fn community_fetch_only_reaches_the_community_endpoints() {
        assert!(is_community_endpoint("https://nuvio.tv/api/supporters/wall"));
        for url in [
            "",
            "http://127.0.0.1:11470/manifest.json",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data",
            "https://nuvio.tv/api/supporters/wall/../../admin",
            "https://nuvio.tv/api/supporters/wall?x=1",
            "file:///C:/Windows/win.ini",
            "https://example.org/",
        ] {
            assert!(!is_community_endpoint(url), "{url}");
        }
    }

    #[test]
    fn community_endpoints_match_the_supporters_page() {
        let page = include_str!("../../ui/src/views/settings/SupportersContributorsPage.svelte");
        for (name, value) in [
            ("CONTRIBUTIONS_URL", COMMUNITY_CONTRIBUTIONS_URL),
            ("SUPPORTERS_WALL_URL", COMMUNITY_SUPPORTERS_WALL_URL),
            ("DONATIONS_BASE_URL", COMMUNITY_DONATIONS_BASE_URL),
        ] {
            assert!(page.contains(&format!("const {name} = \"{value}\";")), "{name}");
        }
    }
}

/// TST-26: `MetaDetailsRepository.fetch` returns the meta this session holds before it asks an
/// addon (`cachedMetaByRequestKey[requestKey]?.let { return it.baseMeta }`).
#[cfg(test)]
mod fetch_meta_cache_tests {
    use super::{ApiState, fetch_meta, fetch_meta_uncached};
    use nuvio_core::home_catalog::HomeCatalogSettings;
    use nuvio_net::{HttpClient, ImageCache, NetConfig};
    use nuvio_storage::Database;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A loopback meta addon; returns its manifest URL and the count of meta requests.
    async fn meta_addon() -> (String, Arc<AtomicUsize>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let metas = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&metas);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let counted = Arc::clone(&counted);
                tokio::spawn(async move {
                    let mut buffer = [0u8; 2048];
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                    let body = if request.contains("/meta/") {
                        counted.fetch_add(1, Ordering::SeqCst);
                        r#"{"meta":{"id":"tt1","type":"movie","name":"Invented","moreLikeThis":[]}}"#
                            .to_owned()
                    } else {
                        r#"{"id":"fixture.meta","version":"1.0.0","name":"Fixture","resources":["meta"],"types":["movie"],"idPrefixes":["tt"],"catalogs":[]}"#.to_owned()
                    };
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        (format!("{base}/manifest.json"), metas)
    }

    async fn state(root: &std::path::Path, manifest_url: &str) -> ApiState {
        let database = Arc::new(Database::open(&root.join("nuvio.db")).unwrap());
        let http = HttpClient::new(NetConfig::default()).unwrap();
        let images = ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        let api = ApiState::new(database, http, images);
        api.repository()
            .install(&api.client, manifest_url, true)
            .await
            .unwrap();
        api
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_held_meta_is_returned_without_asking_the_addon_again() {
        let (url, metas) = meta_addon().await;
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path(), &url).await;
        assert_eq!(fetch_meta(&api, "movie", "tt1").await.unwrap().name, "Invented");
        assert_eq!(metas.load(Ordering::SeqCst), 1);
        // Home's hero, hover trailers, Continue Watching and the player asked again each time.
        for _ in 0..3 {
            assert_eq!(fetch_meta(&api, "movie", "tt1").await.unwrap().name, "Invented");
        }
        // `fetch(cacheResult = false)` reads the held meta too.
        fetch_meta_uncached(&api, "movie", "tt1").await.unwrap();
        assert_eq!(metas.load(Ordering::SeqCst), 1);
        // `MetaDetailsRepository.clear()` (a profile change, a new TMDB key): asked again.
        api.clear_meta_caches();
        fetch_meta(&api, "movie", "tt1").await.unwrap();
        assert_eq!(metas.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_uncached_fetch_keeps_nothing_and_the_held_meta_is_the_base_one() {
        let (url, metas) = meta_addon().await;
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path(), &url).await;
        fetch_meta_uncached(&api, "movie", "tt1").await.unwrap();
        fetch_meta_uncached(&api, "movie", "tt1").await.unwrap();
        assert_eq!(metas.load(Ordering::SeqCst), 2);
        assert!(api.shuffle_cached_meta("movie", "tt1").is_none());
        // `it.baseMeta`: what is returned is the stored meta, not the unreleased-filtered copy.
        let mut held = fetch_meta(&api, "movie", "tt1").await.unwrap();
        held.more_like_this.push(nuvio_core::meta::MetaPreview {
            id: "tt2".into(),
            kind: "movie".into(),
            name: "Upcoming".into(),
            raw_release_date: Some("2999-01-01".into()),
            ..nuvio_core::meta::MetaPreview::default()
        });
        api.cache_meta("movie", "tt1", &held);
        let settings = HomeCatalogSettings {
            hide_unreleased_content: true,
            ..HomeCatalogSettings::default()
        };
        api.set_setting("home_catalog_settings", &settings.encode())
            .unwrap();
        assert_eq!(
            fetch_meta(&api, "movie", "tt1")
                .await
                .unwrap()
                .more_like_this
                .len(),
            1
        );
        assert_eq!(api.cached_meta("movie", "tt1").unwrap().more_like_this.len(), 0);
        assert_eq!(metas.load(Ordering::SeqCst), 3);
    }
}
