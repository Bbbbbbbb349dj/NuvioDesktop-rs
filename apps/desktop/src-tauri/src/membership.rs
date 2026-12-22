//! Supporter membership Tauri shell (`MemberAccessRepository`, `MembershipOverviewRepository`,
//! `ProfileBackgroundRepository`, `MemberAssetStorage.desktop.kt`).

use crate::auth::Shell;
use nuvio_sync::Avatar;
use nuvio_sync::membership::{
    CosmeticEntitlement, MemberAccess, MemberAvatarCatalogItem, MembershipOverview, ProfileBackgroundItem,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub const EVENT_MEMBERSHIP_ACCESS: &str = "membership-access-changed";
pub const EVENT_MEMBERSHIP_ACCESS_VERIFIED: &str = "membership-access-verified";
pub const EVENT_MEMBERSHIP_OVERVIEW: &str = "membership-overview-changed";

const VERIFICATION_INTERVAL: Duration = Duration::from_secs(15 * 60);
const RETRY_DELAYS_MS: [u64; 3] = [1_000, 2_000, 4_000];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MembershipOverviewState {
    pub overview: Option<MembershipOverview>,
    pub is_loading: bool,
    pub is_refreshing: bool,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedMemberAccess {
    user_id: String,
    access: MemberAccess,
}

#[derive(Default)]
struct MembershipInner {
    user_id: Option<String>,
    access: MemberAccess,
    verified_at: Option<Instant>,
    overview_user_id: Option<String>,
    overview: Option<MembershipOverview>,
    backgrounds: Vec<ProfileBackgroundItem>,
    member_avatar_metadata: Vec<MemberAvatarCatalogItem>,
    member_avatars_refreshed: Option<Instant>,
}

pub struct MembershipShell {
    cache_root: PathBuf,
    cache_path: PathBuf,
    inner: Mutex<MembershipInner>,
    started: AtomicBool,
    refresh_generation: AtomicU64,
    refresh_task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl MembershipShell {
    pub fn new(local_cache_root: PathBuf) -> Self {
        let cache_path = local_cache_root.join("membership").join("access.json");
        let mut inner = MembershipInner::default();
        if let Some(cached) = load_cached_access(&cache_path) {
            inner.user_id = Some(cached.user_id);
            inner.access = cached.access;
        }
        if let Ok(bytes) = std::fs::read(
            local_cache_root
                .join("membership")
                .join("background_catalog.json"),
        ) && let Ok(items) = serde_json::from_slice::<Vec<ProfileBackgroundItem>>(&bytes)
        {
            inner.backgrounds = items;
        }
        Self {
            cache_root: local_cache_root,
            cache_path,
            inner: Mutex::new(inner),
            started: AtomicBool::new(false),
            refresh_generation: AtomicU64::new(0),
            refresh_task: Mutex::new(None),
        }
    }

    /// The current supporter access snapshot (cached; never blocks on the network).
    pub fn access_snapshot(&self) -> MemberAccess {
        self.inner
            .lock()
            .map(|guard| guard.access.clone())
            .unwrap_or_default()
    }

    /// Cached supporter avatar metadata (id, storage path); no network call.
    pub fn member_avatar_storage_paths(&self) -> Vec<(String, String)> {
        self.inner
            .lock()
            .map(|guard| {
                guard
                    .member_avatar_metadata
                    .iter()
                    .map(|item| (item.id.clone(), item.storage_path.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn background_cache_dir(&self) -> PathBuf {
        self.cache_root.join("member_profile_backgrounds")
    }

    fn avatar_cache_dir(&self) -> PathBuf {
        self.cache_root.join("member_profile_avatars")
    }

    /// `AvatarRepository.fetchMemberAvatars`: the member-only catalog, images cached on disk.
    pub async fn member_avatars(
        &self,
        accounts: &nuvio_sync::Accounts,
        force: bool,
    ) -> Result<Vec<Avatar>, String> {
        if !self
            .access_snapshot()
            .includes(CosmeticEntitlement::ProfileAvatars)
        {
            return Ok(Vec::new());
        }
        let due = {
            let guard = self.inner.lock().map_err(|_| "membership state poisoned")?;
            force
                || guard.member_avatar_metadata.is_empty()
                || guard
                    .member_avatars_refreshed
                    .is_none_or(|last| last.elapsed() >= VERIFICATION_INTERVAL)
        };
        if due {
            match accounts.get_member_profile_avatar_catalog().await {
                Ok(mut items) => {
                    items.sort_by(|a, b| a.category.cmp(&b.category).then(a.sort_order.cmp(&b.sort_order)));
                    if let Ok(mut guard) = self.inner.lock() {
                        guard.member_avatar_metadata = items;
                        guard.member_avatars_refreshed = Some(Instant::now());
                    }
                }
                Err(error) => log::warn!("Unable to refresh member avatar catalog: {error}"),
            }
        }
        let metadata = self
            .inner
            .lock()
            .map(|guard| guard.member_avatar_metadata.clone())
            .unwrap_or_default();
        if metadata.is_empty() {
            return Ok(Vec::new());
        }
        let dir = self.avatar_cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut result = Vec::new();
        for item in metadata {
            let cache_key = format!("{}-v{}", item.id, item.asset_version);
            let path = dir.join(safe_cache_key(&cache_key));
            let bytes = match std::fs::read(&path) {
                Ok(bytes) if !bytes.is_empty() => bytes,
                _ => match accounts
                    .download_member_asset("membership-profile-avatars", &item.storage_path)
                    .await
                {
                    Ok(bytes) => {
                        let _ = write_atomic(&path, &bytes);
                        bytes
                    }
                    Err(error) => {
                        log::warn!("Unable to download member avatar {}: {error}", item.id);
                        continue;
                    }
                },
            };
            result.push(Avatar {
                id: item.id,
                display_name: item.display_name,
                category: item.category,
                bg_color: item.bg_color,
                image_url: Some(format!("data:image/png;base64,{}", base64_encode(&bytes))),
            });
        }
        Ok(result)
    }

    fn set_access(&self, app: &AppHandle, access: MemberAccess) {
        let changed = self
            .inner
            .lock()
            .map(|mut guard| {
                let changed = guard.access != access;
                guard.access = access.clone();
                changed
            })
            .unwrap_or(false);
        if changed {
            let _ = app.emit(EVENT_MEMBERSHIP_ACCESS, &access);
        }
    }

    /// `MemberAccessRepository.clearLocalState` (called from `LocalAccountDataCleaner`).
    pub fn clear_local_state(&self, app: &AppHandle) {
        self.refresh_generation.fetch_add(1, Ordering::SeqCst);
        if let Some(job) = self
            .refresh_task
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            job.abort();
        }
        if let Ok(mut guard) = self.inner.lock() {
            *guard = MembershipInner::default();
        }
        let _ = std::fs::remove_file(&self.cache_path);
        let _ = app.emit(EVENT_MEMBERSHIP_ACCESS, MemberAccess::none());
        let _ = app.emit(
            EVENT_MEMBERSHIP_OVERVIEW,
            MembershipOverviewState {
                overview: Some(MembershipOverview::default()),
                is_loading: false,
                is_refreshing: false,
                error_message: None,
            },
        );
    }
}

/// `MemberAccessRepository.ensureStarted()` (AppGate.kt:162, MemberAccessRepository.kt:37-51):
/// hydrates cached access at startup, verifies on auth changes and retries every
/// `VerificationIntervalMs` through `refreshIfStale`.
pub(crate) fn ensure_started(app: &AppHandle) {
    let shell = app.state::<MembershipShell>();
    if shell.started.swap(true, Ordering::SeqCst) {
        return;
    }
    spawn_access_refresh(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(VERIFICATION_INTERVAL).await;
            refresh_if_stale(&app).await;
        }
    });
}

fn access_needs_refresh(
    verified_user_id: Option<&str>,
    verified_at: Option<Instant>,
    current_user_id: &str,
    now: Instant,
) -> bool {
    verified_user_id != Some(current_user_id)
        || verified_at.is_none_or(|at| now.saturating_duration_since(at) >= VERIFICATION_INTERVAL)
}

/// `MemberAccessRepository.refreshIfStale` (MemberAccessRepository.kt:58-64): skip unless the
/// session is authenticated and non-anonymous, and either the user changed or verification is
/// at least one `VERIFICATION_INTERVAL` old.
async fn refresh_if_stale(app: &AppHandle) {
    let accounts = match app.state::<Shell>().accounts() {
        Ok(accounts) => accounts,
        Err(_) => return,
    };
    let Some(user) = accounts.current_user().await.filter(|user| !user.is_anonymous) else {
        return;
    };
    let shell = app.state::<MembershipShell>();
    let needs_refresh = match shell.inner.lock() {
        Ok(guard) => access_needs_refresh(
            guard.user_id.as_deref(),
            guard.verified_at,
            user.id.as_str(),
            Instant::now(),
        ),
        Err(_) => return,
    };
    if needs_refresh {
        spawn_access_refresh(app);
    }
}

/// Latest-wins guarded refresh: a new auth-state emission cancels the in-flight verification
/// (upstream `collectLatest` over `AuthRepository.state`) and stale completions are discarded.
pub(crate) fn spawn_access_refresh(app: &AppHandle) {
    let shell = app.state::<MembershipShell>();
    let generation = shell.refresh_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let previous = shell
        .refresh_task
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(job) = previous {
        job.abort();
    }
    let app = app.clone();
    let job = tauri::async_runtime::spawn(async move {
        let shell = app.state::<MembershipShell>();
        let _ = fetch_and_store_access(&app, &shell, false, Some(generation)).await;
    });
    *shell
        .refresh_task
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(job);
}

fn load_cached_access(path: &PathBuf) -> Option<CachedMemberAccess> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn safe_cache_key(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn write_atomic(path: &PathBuf, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

async fn load_background_asset(
    accounts: &nuvio_sync::Accounts,
    dir: &std::path::Path,
    cache_key: &str,
    storage_path: &str,
) -> Result<Vec<u8>, String> {
    let path = dir.join(format!("{}.png", safe_cache_key(cache_key)));
    if let Ok(bytes) = std::fs::read(&path)
        && !bytes.is_empty()
    {
        return Ok(bytes);
    }
    let bytes = accounts
        .download_member_asset("membership-profile-backgrounds", storage_path)
        .await
        .map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn save_cached_access(path: &PathBuf, cached: &CachedMemberAccess) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(cached) {
        let _ = std::fs::write(path, bytes);
    }
}

async fn fetch_and_store_access(
    app: &AppHandle,
    shell: &MembershipShell,
    force: bool,
    generation: Option<u64>,
) -> Result<MemberAccess, String> {
    let accounts = match app.state::<Shell>().accounts() {
        Ok(accounts) => accounts,
        Err(_) => return Ok(MemberAccess::none()),
    };
    // `loadAccess`: signed-out and anonymous sessions see no access; the cache is only
    // cleared by `clearLocalState` (sign-out / account deletion).
    let Some(user) = accounts.current_user().await.filter(|user| !user.is_anonymous) else {
        shell.set_access(app, MemberAccess::none());
        return Ok(MemberAccess::none());
    };

    // `refreshIfStale`: skip the RPC while the same user was verified < 15 min ago.
    if !force && let Ok(guard) = shell.inner.lock() {
        let same_user = guard.user_id.as_deref() == Some(user.id.as_str());
        let fresh = guard
            .verified_at
            .is_some_and(|t| t.elapsed() < VERIFICATION_INTERVAL);
        if same_user && fresh {
            return Ok(guard.access.clone());
        }
    }

    // `loadAccess`: show the cached access for this user while verifying.
    let cached = shell
        .inner
        .lock()
        .ok()
        .filter(|guard| guard.user_id.as_deref() == Some(user.id.as_str()))
        .map(|guard| guard.access.clone())
        .unwrap_or_default();
    shell.set_access(app, cached.clone());

    match fetch_with_retry(&accounts).await {
        Some(access) => {
            if generation
                .is_some_and(|generation| shell.refresh_generation.load(Ordering::SeqCst) != generation)
            {
                return Ok(cached);
            }
            if let Ok(mut guard) = shell.inner.lock() {
                guard.user_id = Some(user.id.clone());
                guard.access = access.clone();
                guard.verified_at = Some(Instant::now());
            }
            save_cached_access(
                &shell.cache_path,
                &CachedMemberAccess {
                    user_id: user.id,
                    access: access.clone(),
                },
            );
            let _ = app.emit(EVENT_MEMBERSHIP_ACCESS, &access);
            let _ = app.emit(EVENT_MEMBERSHIP_ACCESS_VERIFIED, &access);
            Ok(access)
        }
        // "Unable to verify supporter access; retaining cached access".
        None => Ok(cached),
    }
}

/// `fetchWithRetry`: one attempt plus retries after 1 s, 2 s and 4 s.
async fn fetch_with_retry(accounts: &nuvio_sync::Accounts) -> Option<MemberAccess> {
    for (attempt, delay) in RETRY_DELAYS_MS
        .iter()
        .copied()
        .map(Some)
        .chain(std::iter::once(None))
        .enumerate()
    {
        match accounts.get_member_access().await {
            Ok(access) => return Some(access),
            Err(error) => match delay {
                Some(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                None => {
                    log::warn!(
                        "Unable to verify supporter access after {} attempts; retaining cached access: {error}",
                        attempt + 1
                    );
                    return None;
                }
            },
        }
    }
    None
}

#[tauri::command]
pub async fn membership_access_get(
    app: AppHandle,
    shell: State<'_, MembershipShell>,
) -> Result<MemberAccess, String> {
    fetch_and_store_access(&app, &shell, false, None).await
}

#[tauri::command]
pub async fn membership_access_refresh(
    app: AppHandle,
    shell: State<'_, MembershipShell>,
) -> Result<MemberAccess, String> {
    fetch_and_store_access(&app, &shell, true, None).await
}

#[tauri::command]
pub async fn membership_overview_get(
    app: AppHandle,
    shell: State<'_, MembershipShell>,
) -> Result<MembershipOverviewState, String> {
    fetch_overview(&app, &shell, false).await
}

#[tauri::command]
pub async fn membership_overview_refresh(
    app: AppHandle,
    shell: State<'_, MembershipShell>,
) -> Result<MembershipOverviewState, String> {
    // Also refresh member access so supporter badges/themes update in lockstep.
    let _ = fetch_and_store_access(&app, &shell, true, None).await;
    fetch_overview(&app, &shell, true).await
}

async fn fetch_overview(
    app: &AppHandle,
    shell: &MembershipShell,
    force: bool,
) -> Result<MembershipOverviewState, String> {
    let accounts = match app.state::<Shell>().accounts() {
        Ok(accounts) => accounts,
        Err(_) => {
            return Ok(MembershipOverviewState {
                overview: Some(MembershipOverview::default()),
                is_loading: false,
                is_refreshing: false,
                error_message: None,
            });
        }
    };
    let Some(user) = accounts.current_user().await else {
        return Ok(MembershipOverviewState {
            overview: Some(MembershipOverview::default()),
            is_loading: false,
            is_refreshing: false,
            error_message: None,
        });
    };
    if user.is_anonymous {
        return Ok(MembershipOverviewState {
            overview: Some(MembershipOverview::default()),
            is_loading: false,
            is_refreshing: false,
            error_message: None,
        });
    }

    let previous = shell.inner.lock().ok().and_then(|guard| {
        if guard.overview_user_id.as_deref() == Some(user.id.as_str()) {
            guard.overview.clone()
        } else {
            None
        }
    });

    if !force && let Some(overview) = previous.clone() {
        return Ok(MembershipOverviewState {
            overview: Some(overview),
            is_loading: false,
            is_refreshing: false,
            error_message: None,
        });
    }

    match accounts.get_membership_overview().await {
        Ok(overview) => {
            if let Ok(mut guard) = shell.inner.lock() {
                guard.overview_user_id = Some(user.id);
                guard.overview = Some(overview.clone());
            }
            let state = MembershipOverviewState {
                overview: Some(overview),
                is_loading: false,
                is_refreshing: false,
                error_message: None,
            };
            let _ = app.emit(EVENT_MEMBERSHIP_OVERVIEW, &state);
            Ok(state)
        }
        Err(err) => {
            let state = MembershipOverviewState {
                overview: previous,
                is_loading: false,
                is_refreshing: false,
                error_message: Some(err.to_string()),
            };
            let _ = app.emit(EVENT_MEMBERSHIP_OVERVIEW, &state);
            Ok(state)
        }
    }
}

#[tauri::command]
pub async fn membership_backgrounds_list(
    app: AppHandle,
    shell: State<'_, MembershipShell>,
) -> Result<Vec<ProfileBackgroundItem>, String> {
    let access = fetch_and_store_access(&app, &shell, false, None).await?;
    if !access.includes(CosmeticEntitlement::ProfileBackgrounds) {
        return Ok(Vec::new());
    }
    if let Ok(guard) = shell.inner.lock()
        && !guard.backgrounds.is_empty()
    {
        return Ok(guard.backgrounds.clone());
    }
    let accounts = match app.state::<Shell>().accounts() {
        Ok(accounts) => accounts,
        Err(_) => return Ok(Vec::new()),
    };
    let items = accounts
        .get_profile_background_catalog()
        .await
        .map_err(|e| e.to_string())?;
    if let Ok(mut guard) = shell.inner.lock() {
        guard.backgrounds = items.clone();
    }
    if let Some(parent) = shell.cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
        if let Ok(bytes) = serde_json::to_vec(&items) {
            let _ = std::fs::write(parent.join("background_catalog.json"), bytes);
        }
    }
    Ok(items)
}

/// `ProfileBackgroundRepository.loadLandscapeImage`/`loadPortraitImage`: the selected catalog
/// entry's PNG as a data URL, cached under `member_profile_backgrounds/<id>-v<version>`.
#[tauri::command]
pub async fn membership_background_load(
    app: AppHandle,
    shell: State<'_, MembershipShell>,
    id: String,
    portrait: bool,
) -> Result<String, String> {
    let access = fetch_and_store_access(&app, &shell, false, None).await?;
    if !access.includes(CosmeticEntitlement::ProfileBackgrounds) {
        return Err("profile backgrounds require a supporter membership".into());
    }
    let mut item = {
        let guard = shell.inner.lock().map_err(|_| "membership state poisoned")?;
        guard.backgrounds.iter().find(|item| item.id == id).cloned()
    };
    if item.is_none() {
        let accounts = app.state::<Shell>().accounts()?;
        let items = accounts
            .get_profile_background_catalog()
            .await
            .map_err(|e| e.to_string())?;
        if let Some(found) = items.iter().find(|entry| entry.id == id).cloned() {
            item = Some(found);
        }
        if let Ok(mut guard) = shell.inner.lock() {
            guard.backgrounds = items.clone();
        }
        if let Some(parent) = shell.cache_path.parent() {
            let _ = std::fs::create_dir_all(parent);
            if let Ok(bytes) = serde_json::to_vec(&items) {
                let _ = std::fs::write(parent.join("background_catalog.json"), bytes);
            }
        }
    }
    let item = item.ok_or_else(|| format!("unknown profile background: {id}"))?;
    let landscape_path = item.storage_path.trim();
    let portrait_path = item
        .portrait_storage_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty());
    if landscape_path.is_empty() && portrait_path.is_none() {
        return Err("profile background has no storage path".into());
    }
    let dir = shell.background_cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let accounts = app.state::<Shell>().accounts()?;
    let landscape_key = format!("{}-v{}", item.id, item.asset_version);
    let load_landscape = || load_background_asset(&accounts, &dir, &landscape_key, landscape_path);
    let bytes = if portrait {
        match portrait_path {
            Some(portrait_path) => {
                let portrait_key = format!("{}-portrait-v{}", item.id, item.asset_version);
                match load_background_asset(&accounts, &dir, &portrait_key, portrait_path).await {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        log::warn!("Unable to load portrait background {}: {error}", item.id);
                        load_landscape().await?
                    }
                }
            }
            None => load_landscape().await?,
        }
    } else {
        load_landscape().await?
    };
    Ok(format!("data:image/png;base64,{}", base64_encode(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn cache_keys_match_member_asset_storage() {
        assert_eq!(safe_cache_key("winter-v2-portrait"), "winter-v2-portrait");
        assert_eq!(safe_cache_key("a/b c:3"), "a_b_c_3");
    }

    #[test]
    fn refresh_if_stale_matches_upstream_conditions() {
        let now = Instant::now();
        assert!(access_needs_refresh(Some("u1"), Some(now), "u2", now));
        assert!(!access_needs_refresh(Some("u1"), Some(now), "u1", now));
        assert!(access_needs_refresh(
            Some("u1"),
            Some(now),
            "u1",
            now + VERIFICATION_INTERVAL
        ));
        assert!(access_needs_refresh(Some("u1"), None, "u1", now));
        assert!(access_needs_refresh(None, None, "u1", now));
    }
}
