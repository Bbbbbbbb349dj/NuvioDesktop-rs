//! Cloud sync for registered accounts (`SyncManager`).
//!
//! A full pull runs when a profile is selected: the settings blob, addons and plugins first, then the
//! library, watch progress (snapshot) and the Home layout together. An activity pull (the
//! library and the watch progress delta) follows a return to the window and runs every 15
//! minutes. Local changes push after 500 ms. Guests and the local build never sync.
//! Each request is bound to the user and profile that started it and is dropped if either
//! changes; the UI hears `cloud-sync` when pulled data changed.

use crate::api::{ApiState, Change};
use crate::auth::Shell;
use nuvio_addons::transport::ensure_manifest_suffix;
use nuvio_core::addons::ManagedAddon;
use nuvio_core::home_catalog::HomeCatalogDefinition;
use nuvio_sync::{Accounts, AddonPushItem, merge_home_catalog_json};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// A selected profile's Nuvio library has been pulled, or will not be.
pub(crate) const EVENT_LIBRARY_PULLED: &str = "library-pulled";

const PUSH_DEBOUNCE: Duration = Duration::from_millis(500);
/// `CollectionSyncService.PUSH_DEBOUNCE_MS`: collections push 1.5 s after the last change.
const COLLECTIONS_PUSH_DEBOUNCE: Duration = Duration::from_millis(1500);
const FOREGROUND_DELAY: Duration = Duration::from_millis(2500);
const ACTIVITY_MIN_INTERVAL: Duration = Duration::from_secs(2 * 60);
const FULL_MIN_INTERVAL: Duration = Duration::from_secs(10);
const PERIODIC_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// What a pull changed, for the screens that show it.
#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pulled {
    profile: i32,
    addons: bool,
    library: bool,
    home: bool,
    settings: bool,
    progress: bool,
    watched: bool,
    servers: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Token {
    user: String,
    profile: i32,
}

#[derive(Default)]
struct Inner {
    full: Option<(Token, JoinHandle<()>)>,
    activity: Option<(Token, JoinHandle<()>)>,
    periodic: Option<(Token, JoinHandle<()>)>,
    pushes: HashMap<Change, JoinHandle<()>>,
    full_done: Option<(Token, Instant)>,
    activity_done: Option<(Token, Instant)>,
    /// `completedInitialPull`: the Home layout pushes only after its first pull.
    home_ready: Option<Token>,
    /// The selected profile, and whether a pull of its Nuvio library has answered since it was
    /// selected: the library status automation waits for it (REV-02, port only).
    library_gate: Option<(i32, bool)>,
    /// `cachedSharedSettings`: the remote blob, merged under the local keys on push.
    home_remote: Option<(Token, Value)>,
    /// The last pulled (or pushed) profile settings blob; pushes start from it so the sections
    /// this port does not own survive. Pushes wait for the profile's first pull.
    settings_remote: Option<(Token, Option<Value>)>,
    /// The last pulled (or pushed) provider credentials rows; pushes preserve unported providers.
    credentials_remote: Option<(
        Token,
        Vec<nuvio_sync::provider_credentials::ProviderCredentialRow>,
    )>,
}

#[derive(Default)]
pub struct CloudSync {
    inner: Arc<Mutex<Inner>>,
}

fn abort(handle: Option<(Token, JoinHandle<()>)>) {
    if let Some((_, handle)) = handle {
        handle.abort();
    }
}

/// Catalogs the Home can show (`buildHomeCatalogDefinitions`, `shouldShowOnHome`).
fn definitions(api: &ApiState) -> Vec<HomeCatalogDefinition> {
    api.repository()
        .active_manifests()
        .unwrap_or_default()
        .iter()
        .flat_map(|manifest| {
            manifest
                .catalogs
                .iter()
                .filter(|catalog| catalog.shows_on_home())
                .map(|catalog| HomeCatalogDefinition {
                    addon_id: manifest.id.clone(),
                    kind: catalog.kind.clone(),
                    catalog_id: catalog.id.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The registered session, its API state and the token of the active profile.
async fn context(app: &AppHandle) -> Option<(Arc<Accounts>, Arc<ApiState>, Token)> {
    let shell = app.state::<Shell>();
    let accounts = shell.accounts().ok()?;
    let api = shell.active()?;
    accounts.cloud_database().await?;
    let user = accounts.current_user().await?;
    Some((
        accounts,
        Arc::clone(&api),
        Token {
            user: user.id,
            profile: api.profile(),
        },
    ))
}

/// Whether `token` still names the signed-in user and the active profile.
async fn current(app: &AppHandle, token: &Token) -> bool {
    context(app).await.is_some_and(|(_, _, now)| &now == token)
}

impl CloudSync {
    /// Drops every request, the freshness marks and the Home cache (`cancelAccountSync`).
    /// Whether `profile`'s settings pull of this run has applied the account's blob (pushes of
    /// the profile settings wait for it too).
    pub(crate) fn settings_pulled(&self, profile: i32) -> bool {
        self.inner
            .lock()
            .expect("cloud sync")
            .settings_remote
            .as_ref()
            .is_some_and(|(token, _)| token.profile == profile)
    }

    pub fn cancel(&self, app: &AppHandle) {
        app.state::<crate::watch_progress::ProgressSync>().clear();
        app.state::<crate::watched::WatchedSync>().clear();
        let mut inner = self.inner.lock().expect("cloud sync");
        abort(inner.full.take());
        abort(inner.activity.take());
        abort(inner.periodic.take());
        for (_, handle) in inner.pushes.drain() {
            handle.abort();
        }
        *inner = Inner::default();
    }

    /// `pullAllForProfile` (+ `startPeriodicNuvioSyncPull`): ignored when a full pull of this
    /// profile is running or finished less than 10 s ago.
    pub fn pull_profile(&self, app: &AppHandle) {
        // Before anything waits: the status automation must not run ahead of this pull.
        let selected = app.state::<Shell>().active().map(|api| api.profile());
        if let Some(profile) = selected {
            self.await_library(profile);
        }
        let inner = Arc::clone(&self.inner);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let Some((accounts, api, token)) = context(&app).await else {
                // No account: no pull will come.
                if let Some(profile) = selected {
                    app.state::<CloudSync>().library_answered(&app, profile);
                }
                return;
            };
            let mut guard = inner.lock().expect("cloud sync");
            let running = guard
                .full
                .as_ref()
                .is_some_and(|(active, handle)| active == &token && !handle.inner().is_finished());
            let fresh = guard
                .full_done
                .as_ref()
                .is_some_and(|(done, at)| done == &token && at.elapsed() < FULL_MIN_INTERVAL);
            if running || fresh {
                drop(guard);
                if fresh {
                    // That pull brought the library moments ago.
                    app.state::<CloudSync>().library_answered(&app, token.profile);
                }
                return;
            }
            abort(guard.full.take());
            let task = tauri::async_runtime::spawn(full_pull(
                app.clone(),
                Arc::clone(&inner),
                accounts,
                api,
                token.clone(),
            ));
            guard.full = Some((token.clone(), task));
            if guard.periodic.as_ref().is_none_or(|(active, _)| active != &token) {
                abort(guard.periodic.take());
                let periodic =
                    tauri::async_runtime::spawn(periodic(app.clone(), Arc::clone(&inner), token.clone()));
                guard.periodic = Some((token, periodic));
            }
        });
    }

    /// A newly selected profile: its Nuvio library counts as not pulled until a pull answers.
    /// Selecting the same profile again keeps what is known.
    pub(crate) fn await_library(&self, profile: i32) {
        let mut inner = self.inner.lock().expect("cloud sync");
        if inner.library_gate.is_none_or(|(selected, _)| selected != profile) {
            inner.library_gate = Some((profile, false));
        }
    }

    /// A pull of `profile`'s Nuvio library succeeded or failed, or none will be made.
    pub(crate) fn library_answered<R: Runtime>(&self, app: &AppHandle<R>, profile: i32) {
        let first = {
            let mut inner = self.inner.lock().expect("cloud sync");
            let waiting = inner.library_gate == Some((profile, false));
            if waiting {
                inner.library_gate = Some((profile, true));
            }
            waiting
        };
        if first {
            let _ = app.emit(EVENT_LIBRARY_PULLED, ());
        }
    }

    /// Whether the Nuvio library `api` reads is still waiting for its first pull. A provider's
    /// library is never pulled into it, so nothing is waited for while one is the source.
    pub(crate) fn library_awaited(&self, api: &ApiState) -> bool {
        let waiting = self.inner.lock().expect("cloud sync").library_gate == Some((api.profile(), false));
        waiting && library_is_local(api)
    }

    /// `requestForegroundPull`: the library, 2.5 s after the window returns, at most every
    /// two minutes.
    pub fn foreground(&self, app: &AppHandle) {
        let inner = Arc::clone(&self.inner);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let Some((_, _, token)) = context(&app).await else {
                return;
            };
            let mut guard = inner.lock().expect("cloud sync");
            if guard
                .activity
                .as_ref()
                .is_some_and(|(active, handle)| active == &token && !handle.inner().is_finished())
            {
                return;
            }
            abort(guard.activity.take());
            let task = tauri::async_runtime::spawn(activity_pull(
                app.clone(),
                Arc::clone(&inner),
                token.clone(),
                FOREGROUND_DELAY,
                ActivitySteps::ALL,
            ));
            guard.activity = Some((token, task));
        });
    }

    /// A local change: push it after 500 ms, replacing a push of the same kind still waiting.
    pub fn changed(&self, app: &AppHandle, change: Change) {
        let inner = Arc::clone(&self.inner);
        let app = app.clone();
        let mut guard = self.inner.lock().expect("cloud sync");
        if let Some(previous) = guard.pushes.remove(&change) {
            previous.abort();
        }
        let task = tauri::async_runtime::spawn(async move {
            // `triggerPush` takes the token when the change is made: skipped before that
            // profile's first Home pull, dropped when the user or profile changed meanwhile.
            let requested = if change == Change::HomeCatalog {
                let Some((_, _, token)) = context(&app).await else {
                    return;
                };
                if !home_push_requested(&inner, &token) {
                    log::debug!("home catalog push skipped before the initial pull");
                    return;
                }
                Some(token)
            } else {
                None
            };
            tokio::time::sleep(push_debounce(change)).await;
            let Some((accounts, api, token)) = context(&app).await else {
                return;
            };
            if requested.as_ref().is_some_and(|requested| requested != &token) {
                return;
            }
            let result = match change {
                Change::Addons => push_addons(&accounts, &api).await,
                Change::Library => push_library(&accounts, &api, &token).await,
                Change::HomeCatalog => push_home(&inner, &accounts, &api, &token).await,
                Change::ProfileSettings => push_settings(&inner, &accounts, &api, &token).await,
                Change::ProviderCredentials => {
                    push_provider_credentials(&inner, &accounts, &api, &token).await
                }
                Change::MediaServers => {
                    sync_media_servers(&accounts, &api, &token, true)
                        .await
                        .map(|changed| {
                            // A profile that never synced its servers here pulls and merges on its
                            // first push; announce it like a pull (fix review RMSP-02).
                            if let Some(pulled) = pushed_servers_announcement(token.profile, changed) {
                                emit(&app, pulled);
                            }
                        })
                }
                Change::Collections => push_collections(&accounts, &api, &token).await,
            };
            if let Err(error) = result {
                log::warn!("cloud push failed ({change:?}): {error}");
            }
        });
        guard.pushes.insert(change, task);
    }
}

/// How long a local change waits before its push (a newer change of the same kind restarts it).
fn push_debounce(change: Change) -> Duration {
    match change {
        Change::Collections => COLLECTIONS_PUSH_DEBOUNCE,
        _ => PUSH_DEBOUNCE,
    }
}

/// `CollectionSyncService.pushToRemote`: the active profile's collections as
/// `CollectionRepository.exportToJson` gives them, after the debounce.
async fn push_collections(accounts: &Accounts, api: &ApiState, token: &Token) -> Result<(), String> {
    if api.profile() != token.profile {
        return Ok(());
    }
    let json = crate::collections::export_collections_json(api);
    accounts
        .push_collections(token.profile, &json)
        .await
        .map_err(|error| error.to_string())
}

async fn full_pull(
    app: AppHandle,
    inner: Arc<Mutex<Inner>>,
    accounts: Arc<Accounts>,
    api: Arc<ApiState>,
    token: Token,
) {
    log::info!("full profile sync started profile={}", token.profile);
    let mut pulled = Pulled {
        profile: token.profile,
        ..Pulled::default()
    };
    // `runOrderedProfileSync`: profile settings first, then addons, then the rest together.
    let tracking_before = crate::tracking::load_settings(&api);
    let gif_settings_before = crate::collections::mobile_settings_payload(&api);
    let tmdb_key_before = crate::tmdb::load(&api).api_key;
    let settings = pull_settings(&inner, &accounts, &api, &token).await;
    if let Ok(changed) = &settings {
        pulled.settings = *changed;
        // `TmdbSettingsRepository.onProfileChanged()` → `loadFromDisk` (`ProfileSettingsSync.kt:333`):
        // a pulled personal TMDB key drops the held metas (`invalidateMetadata`), which
        // `MetaDetailsRepository.fetch` would otherwise keep returning.
        if *changed && crate::tmdb::load(&api).api_key != tmdb_key_before && current(&app, &token).await {
            api.clear_meta_caches();
            crate::watch_progress::clear_enrichment_cache(&app, &api, token.profile);
        }
        // RPLH-03: the legacy subtitle style of earlier port builds moves into the shared keys only
        // now that the account's blob is applied, and is pushed; the pair stays until a push has
        // carried the keys.
        if current(&app, &token).await
            && crate::subtitle_style_settings::SubtitleStyleStore::new(api.database().clone(), token.profile)
                .migrate_legacy_pending_push()
        {
            pulled.settings = true;
            app.state::<CloudSync>().changed(&app, Change::ProfileSettings);
        }
        // `PlayerSettingsRepository.onProfileChanged()` after `applyRemoteBlob`: a pulled font
        // choice made before ids came from the file content moves to this device's id.
        if current(&app, &token).await
            && crate::subtitle_style_settings::map_legacy_font(
                &app,
                &crate::subtitle_style_settings::SubtitleStyleStore::new(
                    api.database().clone(),
                    token.profile,
                ),
            )
        {
            pulled.settings = true;
            app.state::<CloudSync>().changed(&app, Change::ProfileSettings);
        }
        // `TrackingSettingsRepository.onProfileChanged()` after `applyRemoteBlob`
        // (`ProfileSettingsSync.kt:354-355`): the pulled tracking sources take effect.
        let tracking_after = crate::tracking::load_settings(&api);
        if *changed && tracking_after != tracking_before && current(&app, &token).await {
            crate::tracking::apply_tracking_change(&app, &api, &tracking_before, &tracking_after);
        }
        // `CollectionMobileSettingsRepository.onProfileChanged()` after `applyRemoteBlob`
        // (`ProfileSettingsSync.kt:348-349`): the collections show the pulled GIF overrides.
        if *changed
            && crate::collections::mobile_settings_payload(&api) != gif_settings_before
            && current(&app, &token).await
        {
            let collections =
                crate::collections::changed_payload(&api, crate::collections::load_collections(&api));
            let _ = app.emit(crate::collections::EVENT_COLLECTIONS_CHANGED, &collections);
        }
    }
    if let Ok(true) = pull_provider_credentials(&inner, &accounts, &api, &token).await {
        pulled.settings = true;
    }
    let addons = pull_addons(&app, &accounts, &api).await;
    if let Ok(changed) = &addons {
        pulled.addons = *changed;
    }
    let plugins = crate::plugins::pull_plugins_from_server(&app, &accounts, &api, token.profile).await;
    let (library, progress, watched, home, collections, servers) = tokio::join!(
        pull_library(&app, &accounts, &api, &token),
        pull_progress(&app, &accounts, &api, &token, true),
        pull_watched(&app, &accounts, &api, &token, true),
        pull_home(&inner, &accounts, &api, &token),
        pull_collections(&app, &accounts, &api, &token),
        sync_media_servers(&accounts, &api, &token, false),
    );
    if let Ok(changed) = &library {
        pulled.library = *changed;
    }
    if let Ok(changed) = &home {
        pulled.home = *changed;
    }
    if let Ok(true) = collections {
        pulled.home = true;
    }
    if let Ok(true) = servers {
        pulled.servers = true;
    }
    if let Ok(changed) = &progress {
        pulled.progress = *changed;
    }
    if let Ok(changed) = &watched {
        pulled.watched = *changed;
    }
    for (step, result) in [
        ("profile settings", &settings),
        ("addons", &addons),
        ("plugins", &plugins),
        ("library", &library),
        ("watch progress", &progress),
        ("watched history", &watched),
        ("home catalog", &home),
        ("media servers", &servers),
    ] {
        if let Err(error) = result {
            log::warn!(
                "full profile sync step failed profile={} step={step}: {error}",
                token.profile
            );
        }
    }
    if !current(&app, &token).await {
        return;
    }
    if settings.is_ok()
        && addons.is_ok()
        && plugins.is_ok()
        && library.is_ok()
        && progress.is_ok()
        && watched.is_ok()
        && home.is_ok()
        && servers.is_ok()
    {
        let mut guard = inner.lock().expect("cloud sync");
        guard.full_done = Some((token.clone(), Instant::now()));
        guard.activity_done = Some((token.clone(), Instant::now()));
    }
    emit(&app, pulled);
}

/// Which steps an activity pull runs (`runActivityProfileSync`'s `pullLibrary` /
/// `pullWatchActivity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActivitySteps {
    library: bool,
    watch: bool,
}

impl ActivitySteps {
    const ALL: Self = Self {
        library: true,
        watch: true,
    };

    /// `startPeriodicNuvioSyncPull`: only what Nuvio Sync serves, the library when its effective
    /// source is local and the watch activity when its effective source is Nuvio Sync; `None`
    /// when neither (`SyncManager.kt:523-541`).
    fn periodic(library_is_local: bool, watch_is_nuvio: bool) -> Option<Self> {
        (library_is_local || watch_is_nuvio).then_some(Self {
            library: library_is_local,
            watch: watch_is_nuvio,
        })
    }
}

/// The effective library source is the local (Nuvio) library.
fn library_is_local(api: &ApiState) -> bool {
    !crate::trakt_library::is_active(api)
        && !crate::mdblist_library::is_active(api)
        && !crate::simkl_library::is_active(api)
}

async fn activity_pull(
    app: AppHandle,
    inner: Arc<Mutex<Inner>>,
    token: Token,
    delay: Duration,
    steps: ActivitySteps,
) {
    tokio::time::sleep(delay).await;
    let fresh = inner
        .lock()
        .expect("cloud sync")
        .activity_done
        .as_ref()
        .is_some_and(|(done, at)| done == &token && at.elapsed() < ACTIVITY_MIN_INTERVAL);
    if fresh {
        return;
    }
    let Some((accounts, api, now)) = context(&app).await else {
        return;
    };
    if now != token {
        return;
    }
    // `runActivityProfileSync`: the library and the active watch source together.
    let (library, progress, watched) = tokio::join!(
        async {
            if steps.library {
                pull_library(&app, &accounts, &api, &token).await
            } else {
                Ok(false)
            }
        },
        async {
            if steps.watch {
                pull_progress(&app, &accounts, &api, &token, false).await
            } else {
                Ok(false)
            }
        },
        async {
            if steps.watch {
                pull_watched(&app, &accounts, &api, &token, false).await
            } else {
                Ok(false)
            }
        },
    );
    for (step, result) in [
        ("library", &library),
        ("watch progress", &progress),
        ("watched history", &watched),
    ] {
        if let Err(error) = result {
            log::warn!(
                "activity sync step failed profile={} step={step}: {error}",
                token.profile
            );
        }
    }
    if library.is_ok() && progress.is_ok() && watched.is_ok() {
        inner.lock().expect("cloud sync").activity_done = Some((token.clone(), Instant::now()));
    }
    if current(&app, &token).await {
        emit(
            &app,
            Pulled {
                profile: token.profile,
                library: library.unwrap_or(false),
                progress: progress.unwrap_or(false),
                watched: watched.unwrap_or(false),
                ..Pulled::default()
            },
        );
    }
}

async fn periodic(app: AppHandle, inner: Arc<Mutex<Inner>>, token: Token) {
    loop {
        tokio::time::sleep(PERIODIC_INTERVAL).await;
        let Some((_, api, now)) = context(&app).await else {
            continue;
        };
        if now != token {
            continue;
        }
        let watch_is_nuvio = crate::tracking::progress_source(&api)
            == nuvio_trackers::tracking::WatchProgressSource::NuvioSync;
        if let Some(steps) = ActivitySteps::periodic(library_is_local(&api), watch_is_nuvio) {
            activity_pull(
                app.clone(),
                Arc::clone(&inner),
                token.clone(),
                Duration::ZERO,
                steps,
            )
            .await;
        }
    }
}

/// Whether a pull changed something a screen shows. Media servers count too: upstream screens
/// follow `ServerRepository.uiState`, which `applySync` updates (media servers audit MSP-02).
fn announces_pull(pulled: &Pulled) -> bool {
    pulled.addons || pulled.library || pulled.home || pulled.settings || pulled.progress || pulled.servers
}

/// What a media-server push announces: a `servers` change when its first sync pulled and changed
/// the list (`sync_media_servers` takes the pull branch while `synced_keys` is unknown), nothing
/// otherwise (fix review RMSP-02; upstream screens follow `ServerRepository.uiState`).
fn pushed_servers_announcement(profile: i32, changed: bool) -> Option<Pulled> {
    changed.then_some(Pulled {
        profile,
        servers: true,
        ..Pulled::default()
    })
}

fn emit(app: &AppHandle, pulled: Pulled) {
    if announces_pull(&pulled) {
        let _ = app.emit("cloud-sync", pulled);
    }
    if pulled.library {
        crate::api::emit_library_changed(app);
    }
}

/// `AddonRepository.pullFromServer` for the profile whose addons this one reads.
async fn pull_addons(app: &AppHandle, accounts: &Accounts, api: &Arc<ApiState>) -> Result<bool, String> {
    let profile = api.addon_profile();
    let rows = accounts
        .pull_addon_rows(profile)
        .await
        .map_err(|error| error.to_string())?;
    if api.addon_profile() != profile {
        return Err("profile changed".into());
    }
    let repository = api.repository();
    let existing = repository.load().map_err(|error| error.to_string())?;
    let mut seen = std::collections::HashSet::new();
    let addons: Vec<ManagedAddon> = rows
        .into_iter()
        .filter_map(|row| {
            let url = ensure_manifest_suffix(&row.url);
            seen.insert(url.clone()).then_some((url, row))
        })
        .map(|(url, row)| {
            let mut addon = existing
                .iter()
                .find(|addon| addon.manifest_url == url)
                .cloned()
                .unwrap_or_else(|| ManagedAddon::pending(url.clone(), row.enabled));
            addon.user_set_name = row.name.filter(|name| !name.trim().is_empty());
            addon.enabled = row.enabled;
            addon
        })
        .collect();
    let changed = addons
        .iter()
        .map(|addon| (&addon.manifest_url, &addon.user_set_name, addon.enabled))
        .ne(existing
            .iter()
            .map(|addon| (&addon.manifest_url, &addon.user_set_name, addon.enabled)));
    if changed {
        repository
            .replace_all(&addons)
            .map_err(|error| error.to_string())?;
    }
    // Manifests load in the background, as `refreshAddon` does after a pull.
    let missing: Vec<String> = addons
        .iter()
        .filter(|addon| addon.enabled && addon.manifest.is_none())
        .map(|addon| addon.manifest_url.clone())
        .collect();
    if !missing.is_empty() {
        let app = app.clone();
        let api = Arc::clone(api);
        let profile = api.profile();
        tauri::async_runtime::spawn(async move {
            // `refreshAddon(url)` for each, with the Refreshing state and the kept error.
            crate::api::refresh_addons_tracked(&app, &api, missing, false).await;
            emit(
                &app,
                Pulled {
                    profile,
                    addons: true,
                    ..Pulled::default()
                },
            );
        });
    }
    Ok(changed)
}

/// `AddonRepository.pushToServer`: skipped for a profile using the primary addons.
async fn push_addons(accounts: &Accounts, api: &ApiState) -> Result<(), String> {
    if api.addon_profile() != api.profile() {
        return Ok(());
    }
    let mut seen = std::collections::HashSet::new();
    let items: Vec<AddonPushItem> = api
        .repository()
        .load()
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|addon| seen.insert(addon.manifest_url.clone()))
        .enumerate()
        .map(|(index, addon)| AddonPushItem {
            name: addon
                .user_set_name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .or_else(|| addon.manifest.as_ref().map(|manifest| manifest.name.clone()))
                .unwrap_or_default(),
            url: addon.manifest_url,
            enabled: addon.enabled,
            sort_order: index as i32,
        })
        .collect();
    accounts
        .push_addons(api.profile(), &items)
        .await
        .map_err(|error| error.to_string())
}

/// `LibraryRepository.pullFromServer`: with a library provider as the effective source the
/// provider refreshes instead and Nuvio's library is not pulled (`LibraryRepository.kt:211-219`).
async fn pull_library(
    app: &AppHandle,
    accounts: &Accounts,
    api: &Arc<ApiState>,
    token: &Token,
) -> Result<bool, String> {
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    let automatic = nuvio_trackers::tracking_media::TrackingRefreshIntent::Automatic;
    if crate::trakt_library::is_active(api) {
        app.state::<crate::trakt_library::TraktLibrary>()
            .refresh(app, api, false)
            .await;
        return Ok(false);
    }
    if crate::mdblist_library::is_active(api) {
        crate::mdblist_library::refresh(app, api, automatic).await;
        return Ok(false);
    }
    if crate::simkl_library::is_active(api) {
        crate::simkl_library::refresh(app, api, automatic).await;
        return Ok(false);
    }
    let pulled = accounts
        .pull_library(api.database(), token.profile)
        .await
        .map_err(|error| error.to_string());
    // Success or failure: the status automation may run from here on.
    app.state::<CloudSync>().library_answered(app, token.profile);
    pulled
}

/// `WatchProgressSourceCoordinator.refreshActiveSource` for the Nuvio source: a snapshot on a
/// full pull, the delta on an activity pull.
async fn pull_progress(
    app: &AppHandle,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
    force: bool,
) -> Result<bool, String> {
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    crate::watch_progress::pull(app, accounts, api, token.profile, force).await
}

/// `WatchedRepository.refreshForSource` for the Nuvio source, next to the progress.
async fn pull_watched(
    app: &AppHandle,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
    force: bool,
) -> Result<bool, String> {
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    crate::watched::pull(app, accounts, api, token.profile, force).await
}

async fn push_library(accounts: &Accounts, api: &ApiState, token: &Token) -> Result<(), String> {
    accounts
        .push_library(api.database(), token.profile)
        .await
        .map_err(|error| error.to_string())
}

/// Keys the Home layout keeps from the local copy when the remote lacks them
/// (`HomeCatalogSettingsRepository.knownPreferenceKeys`): the offered catalogs, the collections
/// with folders and this device's media server rows.
fn known_home_keys(api: &ApiState) -> Vec<String> {
    let mut known: Vec<String> = definitions(api).iter().map(HomeCatalogDefinition::key).collect();
    known.extend(
        crate::collections::load_collections(api)
            .into_iter()
            .filter(|collection| !collection.folders.is_empty())
            .map(|collection| format!("collection_{}", collection.id)),
    );
    known.extend(
        crate::servers_catalog::home_definitions(api)
            .into_iter()
            .map(|definition| definition.key),
    );
    known
}

/// `HomeCatalogSettingsSyncService.pullFromServer`.
async fn pull_home(
    inner: &Mutex<Inner>,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<bool, String> {
    let remote = accounts
        .pull_home_catalog(token.profile)
        .await
        .map_err(|error| error.to_string())?;
    store_pulled_home(inner, api, token, remote)
}

/// `pullFromServer` once the blob arrived: `applyFromRemote` on the stored copy of the token's
/// profile (`crate::home_layout::apply_remote`, under the layout lock), then
/// `cachedSharedSettings` and `markInitialPullComplete`. No blob or an unreadable one keeps the
/// local layout and still completes the pull. Never pushes.
fn store_pulled_home(
    inner: &Mutex<Inner>,
    api: &ApiState,
    token: &Token,
    remote: Option<Value>,
) -> Result<bool, String> {
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    let changed = match &remote {
        Some(json) => crate::home_layout::apply_remote(api, token.profile, json, &known_home_keys(api))?,
        None => false,
    };
    let mut guard = inner.lock().expect("cloud sync");
    guard.home_remote = Some((token.clone(), remote.unwrap_or_else(|| serde_json::json!({}))));
    guard.home_ready = Some(token.clone());
    Ok(changed)
}

/// `HomeCatalogSettingsSyncService.triggerPush`: a push is only requested once this user's and
/// profile's first pull completed.
fn home_push_requested(inner: &Mutex<Inner>, token: &Token) -> bool {
    inner.lock().expect("cloud sync").home_ready.as_ref() == Some(token)
}

/// `pushToRemote`: the token profile's stored layout (`exportToSyncPayload`) over the cached
/// remote blob (`mergedSharedPayloadJson`); `None` before that profile's first pull or after a
/// profile switch.
fn home_push_body(inner: &Mutex<Inner>, api: &ApiState, token: &Token) -> Result<Option<Value>, String> {
    let remote = {
        let guard = inner.lock().expect("cloud sync");
        if guard.home_ready.as_ref() != Some(token) {
            return Ok(None);
        }
        guard
            .home_remote
            .as_ref()
            .filter(|(cached, _)| cached == token)
            .map(|(_, json)| json.clone())
    };
    if api.profile() != token.profile {
        return Ok(None);
    }
    let payload = crate::home_layout::stored(api, token.profile)?.to_sync_payload(&definitions(api));
    let local = serde_json::to_value(&payload).map_err(|error| error.to_string())?;
    Ok(Some(merge_home_catalog_json(remote.as_ref(), &local)))
}

/// `HomeCatalogSettingsSyncService.triggerPush` → `pushToRemote`.
async fn push_home(
    inner: &Mutex<Inner>,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<(), String> {
    let Some(merged) = home_push_body(inner, api, token)? else {
        return Ok(());
    };
    accounts
        .push_home_catalog(token.profile, &merged)
        .await
        .map_err(|error| error.to_string())?;
    inner.lock().expect("cloud sync").home_remote = Some((token.clone(), merged));
    Ok(())
}

/// `LibraryRepository.pullFromServer(profileId, refreshIntent)` as the Library screen calls it
/// (Retry, and back online with a remote source; `LibraryScreen.kt:251-284`): the active library
/// provider refreshes with the intent (`LibraryRepository.kt:211-219`), otherwise the signed-in
/// user's Nuvio library is pulled and the screens reload when it changed.
#[tauri::command]
pub fn library_pull(app: AppHandle, user_initiated: bool) {
    let Some(api) = app.state::<Shell>().active() else {
        return;
    };
    if crate::trakt_library::is_active(&api) {
        crate::trakt_library::spawn_refresh(&app, user_initiated);
        return;
    }
    if crate::mdblist_library::is_active(&api) {
        crate::mdblist_library::spawn_refresh(&app, user_initiated);
        return;
    }
    if crate::simkl_library::is_active(&api) {
        crate::simkl_library::spawn_refresh(&app, user_initiated);
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Some((accounts, api, token)) = context(&app).await else {
            return;
        };
        match pull_library(&app, &accounts, &api, &token).await {
            Ok(library) => {
                if current(&app, &token).await {
                    emit(
                        &app,
                        Pulled {
                            profile: token.profile,
                            library,
                            ..Pulled::default()
                        },
                    );
                }
            }
            Err(error) => log::warn!("library pull failed profile={}: {error}", token.profile),
        }
    });
}

/// Called by the UI when the window regains focus (`AppForegroundMonitor`).
#[tauri::command]
pub fn cloud_foreground(app: AppHandle, cloud: tauri::State<'_, CloudSync>) {
    cloud.foreground(&app);
}

async fn pull_collections(
    app: &AppHandle,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<bool, String> {
    let remote = accounts
        .pull_collections(token.profile)
        .await
        .map_err(|e| e.to_string())?;
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    let Some(remote) = remote else {
        return Ok(false);
    };
    let Some(applied) = crate::collections::apply_remote_collections(api, &remote)? else {
        return Ok(false);
    };
    let applied = crate::collections::changed_payload(api, applied);
    let _ = app.emit(crate::collections::EVENT_COLLECTIONS_CHANGED, &applied);
    Ok(true)
}

/// The active profile's settings, as the blob reads and writes them.
struct Store<'a>(&'a ApiState);

impl nuvio_sync::settings_blob::SettingsStore for Store<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get_setting(key).ok().flatten()
    }

    fn set(&self, key: &str, value: Option<&str>) {
        let result = match value {
            Some(value) => self.0.set_setting(key, value),
            None => self.0.remove_setting(key),
        };
        if let Err(error) = result {
            log::warn!("profile setting {key} not stored: {error}");
        }
    }
}

/// `ProfileSettingsSync.pull`: applies the owned keys when the blob differs from the local
/// export; no blob keeps the local settings.
async fn pull_settings(
    inner: &Mutex<Inner>,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<bool, String> {
    let remote = accounts
        .pull_profile_settings(token.profile)
        .await
        .map_err(|error| error.to_string())?;
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    let changed = match &remote {
        Some(blob) if nuvio_sync::settings_blob::export_blob(&Store(api), Some(blob)) != *blob => {
            nuvio_sync::settings_blob::apply_blob(&Store(api), blob)
        }
        _ => false,
    };
    inner.lock().expect("cloud sync").settings_remote = Some((token.clone(), remote));
    Ok(changed)
}

/// `pushCurrentProfileToRemote`, after the profile's first pull.
async fn push_settings(
    inner: &Mutex<Inner>,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<(), String> {
    let base = {
        let guard = inner.lock().expect("cloud sync");
        match &guard.settings_remote {
            Some((pulled, base)) if pulled == token => base.clone(),
            _ => return Ok(()),
        }
    };
    let blob = nuvio_sync::settings_blob::export_blob(&Store(api), base.as_ref());
    // RPLH-03: once the account holds the shared subtitle style, the legacy pair can go.
    let legacy =
        crate::subtitle_style_settings::SubtitleStyleStore::new(api.database().clone(), token.profile);
    if base.as_ref() == Some(&blob) {
        legacy.forget_legacy_once_shared();
        return Ok(());
    }
    accounts
        .push_profile_settings(token.profile, &blob)
        .await
        .map_err(|error| error.to_string())?;
    inner.lock().expect("cloud sync").settings_remote = Some((token.clone(), Some(blob)));
    legacy.forget_legacy_once_shared();
    Ok(())
}

/// Owned provider credential mappings `(supabase provider id, credential field, local key)`.
const OWNED_CREDENTIAL_KEYS: &[(&str, &str, &str)] = &[
    (
        nuvio_sync::provider_credentials::PROVIDER_TMDB,
        nuvio_sync::provider_credentials::PROVIDER_API_KEY_FIELD,
        "tmdb_api_key",
    ),
    (
        nuvio_sync::provider_credentials::PROVIDER_MDBLIST,
        nuvio_sync::provider_credentials::PROVIDER_API_KEY_FIELD,
        "mdblist_api_key",
    ),
    (
        nuvio_sync::provider_credentials::PROVIDER_DEBRID_TORBOX,
        nuvio_sync::provider_credentials::PROVIDER_API_KEY_FIELD,
        "debrid_torbox_api_key",
    ),
    (
        nuvio_sync::provider_credentials::PROVIDER_DEBRID_PREMIUMIZE,
        nuvio_sync::provider_credentials::PROVIDER_API_KEY_FIELD,
        "debrid_premiumize_api_key",
    ),
    (
        nuvio_sync::provider_credentials::PROVIDER_DEBRID_REALDEBRID,
        nuvio_sync::provider_credentials::PROVIDER_API_KEY_FIELD,
        "debrid_real_debrid_api_key",
    ),
    (
        nuvio_sync::provider_credentials::PROVIDER_ANIMESKIP,
        nuvio_sync::provider_credentials::PROVIDER_CLIENT_ID_FIELD,
        crate::api::ANIME_SKIP_CLIENT_ID_KEY,
    ),
    (
        nuvio_sync::provider_credentials::PROVIDER_INTRODB,
        nuvio_sync::provider_credentials::PROVIDER_API_KEY_FIELD,
        crate::api::INTRODB_API_KEY_KEY,
    ),
];

/// `ProviderCredentialSync.syncFromRemote`: pulls provider credentials for the profile and
/// applies owned keys (`tmdb`, `mdblist`, `debrid:*`, `animeskip`, `introdb`), keeping unported providers intact in `credentials_remote`.
async fn pull_provider_credentials(
    inner: &Mutex<Inner>,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<bool, String> {
    let rows = accounts
        .pull_provider_credentials(token.profile)
        .await
        .map_err(|error| error.to_string())?;
    if api.profile() != token.profile {
        return Err("profile changed".into());
    }
    // `mergeRemote` resolves every credential before anything is applied: one malformed row
    // fails the whole sync and keeps the local keys.
    let mut remote = Vec::with_capacity(OWNED_CREDENTIAL_KEYS.len());
    for &(provider, field, local_key) in OWNED_CREDENTIAL_KEYS {
        let value = nuvio_sync::provider_credentials::resolve_remote_credential(&rows, provider, field)
            .map_err(|invalid| format!("invalid credential payload for {}", invalid.provider))?;
        remote.push((local_key, value));
    }
    let mut changed = false;
    for (local_key, remote_val) in remote {
        let local_val = api.get_setting(local_key).ok().flatten().unwrap_or_default();
        if remote_val != local_val {
            api.set_setting(local_key, &remote_val)
                .map_err(|e| e.to_string())?;
            changed = true;
        }
    }
    inner.lock().expect("cloud sync").credentials_remote = Some((token.clone(), rows));
    Ok(changed)
}

/// `ProviderCredentialSync.pushSnapshot`: pushes owned provider credentials merged over the
/// profile's last pulled baseline so unported providers survive on the server.
async fn push_provider_credentials(
    inner: &Mutex<Inner>,
    accounts: &Accounts,
    api: &ApiState,
    token: &Token,
) -> Result<(), String> {
    let base = {
        let guard = inner.lock().expect("cloud sync");
        match &guard.credentials_remote {
            Some((pulled, rows)) if pulled == token => rows.clone(),
            _ => return Ok(()),
        }
    };
    let updates: Vec<nuvio_sync::provider_credentials::ProviderCredentialRow> = OWNED_CREDENTIAL_KEYS
        .iter()
        .map(|&(provider, field, local_key)| {
            let val = api.get_setting(local_key).ok().flatten().unwrap_or_default();
            nuvio_sync::provider_credentials::ProviderCredentialRow::with_field(provider, field, &val)
        })
        .collect();
    let merged = nuvio_sync::provider_credentials::merge_credentials_for_push(&base, &updates);
    if merged == base {
        return Ok(());
    }
    accounts
        .push_provider_credentials(token.profile, &merged)
        .await
        .map_err(|error| error.to_string())?;
    inner.lock().expect("cloud sync").credentials_remote = Some((token.clone(), merged));
    Ok(())
}

fn refused_server_types() -> &'static nuvio_engines::servers::sync::RefusedServerTypes {
    static REFUSED: std::sync::OnceLock<nuvio_engines::servers::sync::RefusedServerTypes> =
        std::sync::OnceLock::new();
    REFUSED.get_or_init(|| {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        nuvio_engines::servers::sync::RefusedServerTypes::new(|| {
            START.get_or_init(std::time::Instant::now).elapsed().as_millis() as i64
        })
    })
}

fn media_server_sync_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

async fn push_media_servers_snapshot(
    accounts: &Arc<Accounts>,
    api: &ApiState,
    token: &Token,
    snapshot: nuvio_engines::servers::sync::ServerSyncSnapshot,
) -> Result<(), String> {
    let total = snapshot.servers.len();
    let uploaded = refused_server_types()
        .upload(snapshot, |allowed| {
            let accounts = Arc::clone(accounts);
            let payload = nuvio_engines::servers::sync::to_sync_payload(&allowed.servers);
            async move { accounts.push_media_servers(allowed.profile_id, &payload).await }
        })
        .await
        .map_err(|error| error.to_string())?;
    crate::servers::server_sync_mark_pushed(api, &uploaded);
    if uploaded.servers.len() < total {
        log::info!(
            "Media server push filtered refused providers in profile {}",
            uploaded.profile_id
        );
    }
    let _ = token;
    Ok(())
}

async fn sync_media_servers(
    accounts: &Arc<Accounts>,
    api: &ApiState,
    token: &Token,
    push_only: bool,
) -> Result<bool, String> {
    if api.profile() != token.profile {
        return Ok(false);
    }
    let _guard = media_server_sync_lock().lock().await;
    let Some(local) = crate::servers::server_sync_snapshot(api, token.profile) else {
        return Ok(false);
    };
    if local.synced_keys.is_some() && (push_only || local.pending_push) {
        if local.pending_push {
            push_media_servers_snapshot(accounts, api, token, local).await?;
        }
        return Ok(false);
    }
    let remote = accounts
        .pull_media_servers(token.profile)
        .await
        .map_err(|error| error.to_string())?;
    if api.profile() != token.profile {
        return Ok(false);
    }
    let Some(remote_json) = remote else {
        if !local.servers.is_empty() || local.pending_push {
            push_media_servers_snapshot(accounts, api, token, local.clone()).await?;
        }
        return Ok(false);
    };
    let remote_servers: Vec<nuvio_engines::servers::sync::SyncedServer> =
        serde_json::from_value(remote_json).map_err(|error| error.to_string())?;
    let merged = nuvio_engines::servers::sync::merge_synced_servers(
        &local.servers,
        &remote_servers,
        local.synced_keys.as_ref(),
    );
    let remote_keys: std::collections::HashSet<String> = remote_servers
        .iter()
        .map(nuvio_engines::servers::sync::SyncedServer::key)
        .collect();
    if !crate::servers::server_sync_apply(api, &local, &merged, &remote_keys) {
        return Ok(false);
    }
    if merged.iter().any(|server| {
        !remote_keys.contains(&server.key()) && !refused_server_types().is_refused(&server.provider_id)
    }) && let Some(snapshot) = crate::servers::server_sync_snapshot(api, token.profile)
    {
        push_media_servers_snapshot(accounts, api, token, snapshot).await?;
    }
    Ok(merged != local.servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cloud sync audit CS-08: collections push 1.5 s after the last change
    /// (`CollectionSyncService.PUSH_DEBOUNCE_MS`), the other kinds after 500 ms.
    #[test]
    fn collections_push_after_their_own_debounce() {
        assert_eq!(push_debounce(Change::Collections), Duration::from_millis(1500));
        for change in [
            Change::Addons,
            Change::Library,
            Change::HomeCatalog,
            Change::ProfileSettings,
            Change::ProviderCredentials,
            Change::MediaServers,
        ] {
            assert_eq!(push_debounce(change), Duration::from_millis(500));
        }
    }

    /// Media servers audit MSP-02: a pull that only changed the media servers is announced,
    /// so the screens that show them reload (upstream follows `ServerRepository.uiState`).
    /// Fix review RMSP-02: a media-server push whose first sync changed the list announces a
    /// `servers` pull for its profile; an ordinary push announces nothing.
    #[test]
    fn a_media_server_push_that_changed_the_list_is_announced() {
        assert!(pushed_servers_announcement(2, false).is_none());
        let pulled = pushed_servers_announcement(2, true).expect("announced");
        assert!(announces_pull(&pulled));
        assert_eq!(
            serde_json::to_value(pulled).unwrap(),
            serde_json::json!({
                "profile": 2, "addons": false, "library": false, "home": false,
                "settings": false, "progress": false, "watched": false, "servers": true
            })
        );
    }

    #[test]
    fn a_pull_that_only_changed_media_servers_is_announced() {
        assert!(!announces_pull(&Pulled::default()));
        assert!(announces_pull(&Pulled {
            servers: true,
            ..Pulled::default()
        }));
    }

    /// Cloud sync audit CS-07: the periodic pull asks Nuvio only for what it serves
    /// (`SyncManager.startPeriodicNuvioSyncPull`).
    #[test]
    fn periodic_pull_runs_only_the_nuvio_sources() {
        assert_eq!(ActivitySteps::periodic(true, true), Some(ActivitySteps::ALL));
        assert_eq!(
            ActivitySteps::periodic(false, true),
            Some(ActivitySteps {
                library: false,
                watch: true
            })
        );
        assert_eq!(
            ActivitySteps::periodic(true, false),
            Some(ActivitySteps {
                library: true,
                watch: false
            })
        );
        assert_eq!(ActivitySteps::periodic(false, false), None);
    }

    /// Home layout integrity (LAY-01..LAY-04): the start-up pull, the screens' normalizations and
    /// the user's changes against local fakes only (no network). The "screen" below does what the
    /// Home and the Home layout page do through `lib/homeLayoutStore.ts`: read the stored copy,
    /// add the catalogs and collections it knows, write with the revision it read, and start again
    /// from the newest copy when the write is refused.
    mod home_layout_integrity {
        use super::super::*;
        use crate::home_layout::{self, HomeLayoutSnapshot, HomeLayoutStatus, Writer};
        use nuvio_core::home_catalog::{HomeCatalogPreference, HomeCatalogSettings};
        use nuvio_net::{HttpClient, ImageCache, NetConfig};
        use nuvio_storage::Database;

        const CATALOGS: [&str; 3] = ["a:movie:one", "a:series:two", "b:movie:three"];
        const COLLECTIONS: [&str; 2] = ["collection_c1", "collection_c2"];

        struct Device {
            _dir: tempfile::TempDir,
            api: ApiState,
            inner: Mutex<Inner>,
            /// `Change`s the commands announced (each `HomeCatalog` one asks for a push).
            announced: Arc<Mutex<Vec<Change>>>,
        }

        fn device() -> Device {
            let dir = tempfile::tempdir().unwrap();
            let database = Arc::new(Database::open(&dir.path().join("account.db")).unwrap());
            let http = HttpClient::new(NetConfig::default()).unwrap();
            let images = ImageCache::new(http.clone(), dir.path().join("images"), 1024).unwrap();
            let api = ApiState::new(database, http, images);
            let announced = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&announced);
            api.set_notifier(Some(Arc::new(move |change| sink.lock().unwrap().push(change))));
            Device {
                _dir: dir,
                api,
                inner: Mutex::new(Inner::default()),
                announced,
            }
        }

        fn token(profile: i32) -> Token {
            Token {
                user: "user-1".into(),
                profile,
            }
        }

        /// The collections a pull stored (their keys are `knownPreferenceKeys`).
        fn store_collections(api: &ApiState) {
            let collections: Vec<Value> = COLLECTIONS
                .iter()
                .map(|key| {
                    serde_json::json!({
                        "id": key.trim_start_matches("collection_"),
                        "title": "Synthetic",
                        "folders": [{"id": "f", "title": "F"}],
                    })
                })
                .collect();
            api.set_setting("collections_json", &Value::Array(collections).to_string())
                .unwrap();
        }

        /// The account's layout: custom titles, hidden catalogs, its own order.
        fn account_layout() -> HomeCatalogSettings {
            let item = |key: &str, order, enabled, title: &str| HomeCatalogPreference {
                key: key.into(),
                custom_title: title.into(),
                enabled,
                hero_source_enabled: false,
                order,
            };
            HomeCatalogSettings {
                items: vec![
                    item("b:movie:three", 0, true, "Picked"),
                    item("collection_c2", 1, true, ""),
                    item("a:movie:one", 2, false, ""),
                    item("collection_c1", 3, false, ""),
                    item("a:series:two", 4, true, "Shows"),
                    item("gone:movie:old", 5, false, ""),
                ],
                ..HomeCatalogSettings::default()
            }
        }

        fn remote_blob(settings: &HomeCatalogSettings) -> Value {
            serde_json::to_value(settings.to_sync_payload(&[])).unwrap()
        }

        /// `normalizeHomeCatalogSettings` as far as these tests need it: keep every stored
        /// preference and append what the screen knows and the copy lacks, enabled, after the
        /// highest order (collections first when the addons are not known yet).
        fn add_missing(
            settings: &HomeCatalogSettings,
            catalogs: &[&str],
            collections: &[&str],
        ) -> HomeCatalogSettings {
            let mut next = settings.clone();
            let mut order = next.items.iter().map(|item| item.order).max().unwrap_or(-1) + 1;
            for key in catalogs.iter().chain(collections) {
                if next.items.iter().any(|item| item.key == *key) {
                    continue;
                }
                next.items.push(HomeCatalogPreference {
                    key: (*key).into(),
                    order,
                    hero_source_enabled: false,
                    ..HomeCatalogPreference::default()
                });
                order += 1;
            }
            next
        }

        /// One screen normalization starting from `copy` (the copy the screen holds).
        fn screen_normalizes(
            api: &ApiState,
            copy: HomeLayoutSnapshot,
            catalogs: &[&str],
            collections: &[&str],
        ) -> HomeLayoutSnapshot {
            let mut snapshot = copy;
            for _ in 0..5 {
                let next = add_missing(&snapshot.settings, catalogs, collections);
                let outcome = home_layout::write(api, &snapshot.revision, next, Writer::Normalize).unwrap();
                if outcome.status != HomeLayoutStatus::Conflict {
                    return outcome.snapshot;
                }
                snapshot = outcome.snapshot;
            }
            panic!("no write after five attempts");
        }

        fn stored(api: &ApiState, profile: i32) -> HomeCatalogSettings {
            home_layout::stored(api, profile).unwrap()
        }

        fn item<'a>(settings: &'a HomeCatalogSettings, key: &str) -> &'a HomeCatalogPreference {
            settings.items.iter().find(|item| item.key == key).unwrap()
        }

        /// The account's choices survived: titles, hidden rows and the relative order.
        fn assert_account_layout_kept(settings: &HomeCatalogSettings) {
            assert_eq!(item(settings, "b:movie:three").custom_title, "Picked");
            assert_eq!(item(settings, "a:series:two").custom_title, "Shows");
            assert!(!item(settings, "a:movie:one").enabled);
            assert!(!item(settings, "collection_c1").enabled);
            let order: Vec<&str> = settings.items.iter().map(|item| item.key.as_str()).collect();
            let position = |key| order.iter().position(|candidate| *candidate == key).unwrap();
            assert!(position("b:movie:three") < position("collection_c2"));
            assert!(position("collection_c2") < position("a:movie:one"));
            assert!(position("a:movie:one") < position("collection_c1"));
            assert!(position("collection_c1") < position("a:series:two"));
        }

        fn pushes(device: &Device) -> usize {
            device
                .announced
                .lock()
                .unwrap()
                .iter()
                .filter(|change| **change == Change::HomeCatalog)
                .count()
        }

        /// What `push_home` would send for `token` now (`None`: it sends nothing).
        fn push_body(device: &Device, token: &Token) -> Option<HomeCatalogSettings> {
            home_push_body(&device.inner, &device.api, token)
                .unwrap()
                .map(|json| {
                    let payload: nuvio_core::home_catalog::SyncHomeCatalogPayload =
                        serde_json::from_value(json).unwrap();
                    HomeCatalogSettings::default().apply_sync_payload(&payload, &[])
                })
        }

        /// A fresh install with no local layout and a slow pull: the screen writes its default
        /// before the pull, the pull lands, and nothing is ever pushed by the screens.
        #[test]
        fn a_fresh_install_with_a_slow_pull_keeps_the_account_layout() {
            let device = device();
            let token = token(1);
            let before = home_layout::read(&device.api).unwrap();
            assert!(before.settings.items.is_empty());
            // Home opens before the pull: it writes the default for what it knows.
            let default = screen_normalizes(&device.api, before, &CATALOGS, &[]);
            assert!(default.settings.items.iter().all(|item| item.enabled));
            assert!(!home_push_requested(&device.inner, &token));
            assert!(push_body(&device, &token).is_none());

            // The slow pull lands.
            store_collections(&device.api);
            assert!(
                store_pulled_home(
                    &device.inner,
                    &device.api,
                    &token,
                    Some(remote_blob(&account_layout()))
                )
                .unwrap()
            );
            assert_account_layout_kept(&stored(&device.api, 1));

            // The Home normalizes the copy it read before the pull: refused, then redone on the
            // pulled layout.
            let after = screen_normalizes(&device.api, default, &CATALOGS, &COLLECTIONS);
            assert_account_layout_kept(&after.settings);
            assert_account_layout_kept(&stored(&device.api, 1));
            assert_eq!(pushes(&device), 0, "a normalization never asks for a push");
            // A push sent now would carry the account's layout, not the default.
            assert_account_layout_kept(&push_body(&device, &token).unwrap());
        }

        /// The Ubuntu sign-in of 2026-12-19: the collections pull runs beside the Home layout pull
        /// and announces the collections after the layout was stored; the Home still holds the
        /// empty copy it read when it opened and knows no addon catalog yet. Before the fix it
        /// wrote the collections over the pulled layout and pushed it, then appended the catalogs
        /// at the end of the pull and pushed again: collections first, every catalog enabled, no
        /// custom title.
        #[test]
        fn the_collections_pull_racing_the_home_pull_keeps_the_account_order() {
            let device = device();
            let token = token(1);
            let opened = home_layout::read(&device.api).unwrap();
            store_collections(&device.api);
            assert!(
                store_pulled_home(
                    &device.inner,
                    &device.api,
                    &token,
                    Some(remote_blob(&account_layout()))
                )
                .unwrap()
            );
            assert!(home_push_requested(&device.inner, &token));

            // `collections-changed` with the copy read at open and no addon catalogs known.
            let collections_only = add_missing(&opened.settings, &[], &COLLECTIONS);
            let refused =
                home_layout::write(&device.api, &opened.revision, collections_only, Writer::Normalize)
                    .unwrap();
            assert_eq!(refused.status, HomeLayoutStatus::Conflict);
            let after_collections = screen_normalizes(&device.api, refused.snapshot, &[], &COLLECTIONS);
            assert_account_layout_kept(&after_collections.settings);

            // End of the pull: the Home reloads with the addons and normalizes again.
            let after_reload = screen_normalizes(&device.api, opened, &CATALOGS, &COLLECTIONS);
            let kept = stored(&device.api, 1);
            assert_eq!(after_reload.settings, kept);
            assert_account_layout_kept(&kept);
            assert_eq!(kept.items.iter().filter(|item| item.enabled).count(), 3);
            assert_eq!(pushes(&device), 0);
        }

        /// An offline start: the pull fails, so no push is requested (upstream's `triggerPush`
        /// skips until `completedInitialPull`). Back online the pull applies the account's layout
        /// and a user change then pushes that layout with the change.
        #[test]
        fn an_offline_start_never_pushes_until_the_pull_and_then_only_the_user_change() {
            let device = device();
            let token = token(1);
            let start = home_layout::read(&device.api).unwrap();
            let offline = screen_normalizes(&device.api, start, &CATALOGS, &[]);
            // A user change while offline: stored and announced, but the push is not requested.
            let mut hidden = offline.settings.clone();
            hidden.items[0].enabled = false;
            let outcome = home_layout::write(
                &device.api,
                &offline.revision,
                hidden,
                Writer::User { push: true },
            )
            .unwrap();
            assert_eq!(outcome.status, HomeLayoutStatus::Written);
            assert_eq!(pushes(&device), 1);
            assert!(!home_push_requested(&device.inner, &token));
            assert!(push_body(&device, &token).is_none());

            // Online again: the pull lands and replaces the offline copy.
            store_collections(&device.api);
            store_pulled_home(
                &device.inner,
                &device.api,
                &token,
                Some(remote_blob(&account_layout())),
            )
            .unwrap();
            let pulled = screen_normalizes(&device.api, outcome.snapshot, &CATALOGS, &COLLECTIONS);
            assert_account_layout_kept(&pulled.settings);

            // A user change now: the push carries the account's layout plus that change.
            let mut renamed = pulled.settings.clone();
            renamed
                .items
                .iter_mut()
                .find(|item| item.key == "collection_c2")
                .unwrap()
                .custom_title = "Renamed".into();
            let outcome = home_layout::write(
                &device.api,
                &pulled.revision,
                renamed,
                Writer::User { push: true },
            )
            .unwrap();
            assert_eq!(outcome.status, HomeLayoutStatus::Written);
            assert!(home_push_requested(&device.inner, &token));
            let body = push_body(&device, &token).unwrap();
            assert_account_layout_kept(&body);
            assert_eq!(item(&body, "collection_c2").custom_title, "Renamed");
        }

        /// Sign-in on a new device: the account's blob carries a catalog this device does not
        /// offer; it survives the pull and the push that follows a user change.
        #[test]
        fn sign_in_on_a_new_device_pushes_only_the_account_layout_with_the_users_change() {
            let device = device();
            let token = token(1);
            let opened = home_layout::read(&device.api).unwrap();
            store_collections(&device.api);
            store_pulled_home(
                &device.inner,
                &device.api,
                &token,
                Some(remote_blob(&account_layout())),
            )
            .unwrap();
            let normalized = screen_normalizes(&device.api, opened, &CATALOGS, &COLLECTIONS);
            assert!(
                normalized
                    .settings
                    .items
                    .iter()
                    .any(|item| item.key == "gone:movie:old")
            );
            assert_eq!(pushes(&device), 0);

            // The user moves a row: written on the newest copy and pushed once.
            let mut moved = normalized.settings.clone();
            for preference in &mut moved.items {
                if preference.key == "a:series:two" {
                    preference.order = -1;
                }
            }
            let outcome = home_layout::write(
                &device.api,
                &normalized.revision,
                moved,
                Writer::User { push: true },
            )
            .unwrap();
            assert_eq!(outcome.status, HomeLayoutStatus::Written);
            assert_eq!(pushes(&device), 1);
            let body = push_body(&device, &token).unwrap();
            assert_eq!(body.items[0].key, "a:series:two");
            assert!(
                body.items
                    .iter()
                    .any(|item| item.key == "gone:movie:old" && !item.enabled)
            );
            assert_eq!(item(&body, "b:movie:three").custom_title, "Picked");
        }

        /// A profile switch while the first profile's pull, a screen write and a push are under
        /// way: none of them touches the second profile, and the second profile pushes nothing
        /// before its own pull.
        #[test]
        fn a_profile_switch_keeps_each_profiles_layout_apart() {
            let device = device();
            let first = token(1);
            let second = token(2);
            store_collections(&device.api);
            store_pulled_home(
                &device.inner,
                &device.api,
                &first,
                Some(remote_blob(&account_layout())),
            )
            .unwrap();
            let held = home_layout::read(&device.api).unwrap();

            device.api.set_profile(2, 2);
            // The first profile's screen write lands after the switch: refused.
            let outcome = home_layout::write(
                &device.api,
                &held.revision,
                add_missing(&held.settings, &CATALOGS, &COLLECTIONS),
                Writer::User { push: true },
            )
            .unwrap();
            assert_eq!(outcome.status, HomeLayoutStatus::Conflict);
            assert!(stored(&device.api, 2).items.is_empty());
            // A late pull of the first profile is refused, a push for it sends nothing.
            assert!(
                store_pulled_home(
                    &device.inner,
                    &device.api,
                    &first,
                    Some(remote_blob(&account_layout()))
                )
                .is_err()
            );
            assert!(push_body(&device, &first).is_none());
            // The second profile pushes nothing before its own pull.
            assert!(!home_push_requested(&device.inner, &second));
            assert!(push_body(&device, &second).is_none());
            assert!(stored(&device.api, 2).items.is_empty());
            assert_account_layout_kept(&stored(&device.api, 1));
            assert_eq!(pushes(&device), 0);

            // Its own pull without a blob keeps its (empty) layout and completes the pull.
            assert!(!store_pulled_home(&device.inner, &device.api, &second, None).unwrap());
            assert!(home_push_requested(&device.inner, &second));
            assert!(!home_push_requested(&device.inner, &first));
        }
    }
}
