use crate::{
    api::{self, ApiState},
    player_host::PlayerHost,
};
use nuvio_storage::Database;
use nuvio_sync::{Accounts, AuthError, Device, LinkStatus, Server, User};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tauri::{
    AppHandle, Manager, State,
    ipc::{CommandArg, CommandItem, InvokeError},
};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct ActiveApi(Arc<ApiState>);

/// `AuthRepository.signOutIfSessionInvalid`: `invalid = if (isJwtExpiredError()) refreshRejected()
/// else isDeletedAccountError()`. `Accounts::authorized` already runs both checks: a rejected
/// refresh or a deleted account resets the session to `Lost` and answers `Expired`. Any other
/// error keeps the session, a 401 answered after a successful refresh included, and so does an
/// `Expired` from a call that outlived a sign-out (the session is then `SignedOut`, not `Lost`).
pub(crate) async fn sign_out_if_session_invalid(app: &AppHandle, error: &AuthError) {
    if !matches!(error, AuthError::Expired) {
        return;
    }
    let shell = app.state::<Shell>();
    if let Ok(accounts) = shell.accounts()
        && accounts.signed_out_notice().await
    {
        // `clearLocalSessionAfterRemoteInvalidation` → `resetAfterLostSession`: `Accounts` already
        // cleared the session locally (no logout with the rejected token) and keeps the
        // signed-out notice; the app runs the same `LocalAccountDataCleaner.wipe` as a sign-out.
        crate::account_wipe::clear_local_account_state(app, shell.active().as_deref());
        shell.disconnect(|| {
            app.state::<PlayerHost>().close(app, "session-expired");
        });
        if accounts.take_ended_session() {
            crate::account_wipe::wipe_device_data(app).await;
        }
        crate::party::on_auth_changed(app).await;
        crate::audiosync::sync_shell_from_api(app);
    }
}

impl ActiveApi {
    /// The shared API state, for work that outlives the command.
    pub fn shared(&self) -> Arc<ApiState> {
        Arc::clone(&self.0)
    }

    pub(crate) fn from_shared(api: Arc<ApiState>) -> Self {
        Self(api)
    }
}

impl std::ops::Deref for ActiveApi {
    type Target = ApiState;
    fn deref(&self) -> &ApiState {
        &self.0
    }
}

impl<'de, R: tauri::Runtime> CommandArg<'de, R> for ActiveApi {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let shell = State::<Shell>::from_command(command)?;
        shell
            .active()
            .map(Self)
            .ok_or_else(|| InvokeError::from("No active account"))
    }
}

pub struct Shell {
    servers: std::sync::Mutex<Option<Servers>>,
    api: RwLock<Option<Arc<ApiState>>>,
    cache: PathBuf,
    transition: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub(crate) struct PartyServerConfig {
    pub backend_url: String,
    pub publishable_key: String,
    pub supports_watch_party: bool,
    pub custom: bool,
}

struct Servers {
    accounts: Arc<Accounts>,
    preferences: Database,
    official: Server,
    custom: Option<Server>,
    review: Option<(String, Server)>,
    discovery: Option<String>,
    link: Option<(String, CancellationToken)>,
}

impl Servers {
    fn cancel(&mut self) {
        if let Some((_, token)) = self.link.take() {
            token.cancel();
        }
    }

    fn selected(&self) -> &Server {
        self.custom.as_ref().unwrap_or(&self.official)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    scope: Option<String>,
    configured: bool,
    custom: Option<String>,
    link: bool,
    user: Option<User>,
    notice: bool,
    expires_in: Option<u64>,
    /// True while the stored session could not be refreshed/validated and is being retried.
    retrying: bool,
}

fn configuration() -> Result<Option<Server>, String> {
    let mut fallback = option_env!("SUPABASE_FALLBACK_URL")
        .unwrap_or_default()
        .to_owned();
    let mut url = option_env!("SUPABASE_URL").unwrap_or_default().to_owned();
    let mut key = option_env!("SUPABASE_ANON_KEY").unwrap_or_default().to_owned();
    #[cfg(debug_assertions)]
    {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.env.local");
        if path.exists() {
            for entry in dotenvy::from_path_iter(path).map_err(|_| "Cannot read .env.local")? {
                let (name, value) = entry.map_err(|_| "Invalid .env.local")?;
                match name.as_str() {
                    "SUPABASE_URL" => url = value,
                    "SUPABASE_FALLBACK_URL" => fallback = value,
                    "SUPABASE_ANON_KEY" => key = value,
                    _ => {}
                }
            }
        }
    }
    // SEC-03: process environment overrides only in debug builds.
    url = crate::build_env::runtime_override("SUPABASE_URL").unwrap_or(url);
    fallback = crate::build_env::runtime_override("SUPABASE_FALLBACK_URL").unwrap_or(fallback);
    key = crate::build_env::runtime_override("SUPABASE_ANON_KEY").unwrap_or(key);
    match (url.trim().is_empty(), key.trim().is_empty()) {
        (true, true) => Ok(None),
        (false, false) => Server::official(url, key)
            .with_fallback(&fallback)
            .map(Some)
            .map_err(|error| error.to_string()),
        _ => Err("Set both SUPABASE_URL and SUPABASE_ANON_KEY".into()),
    }
}

impl Shell {
    pub fn open(root: PathBuf, cache: PathBuf) -> Result<Self, String> {
        Self::from_config(root, cache, configuration()?)
    }

    fn from_config(root: PathBuf, cache: PathBuf, config: Option<Server>) -> Result<Self, String> {
        let servers = if let Some(official) = config {
            let preferences = Database::open(&root.join("server.db")).map_err(|error| error.to_string())?;
            let value = preferences
                .get_setting("custom_server")
                .map_err(|error| error.to_string())?;
            // `ServerConfigurationStorage.loadCustom`: an unreadable configuration is the official
            // server (`loadActiveConfiguration`), never a failed launch.
            let mut custom: Option<Server> =
                if nuvio_core::app_feature_policy::DESKTOP.custom_server_connections_enabled {
                    serde_json::from_str(value.as_deref().unwrap_or("null")).unwrap_or_else(|_| {
                        log::warn!("ignoring an unreadable custom server configuration");
                        None
                    })
                } else {
                    None
                };
            let accounts = match custom.as_ref().map(|server| server.open(&root)) {
                Some(Ok(accounts)) => accounts,
                Some(Err(AuthError::Configuration)) => {
                    log::warn!("ignoring a custom server the app can no longer use");
                    custom = None;
                    official.open(&root).map_err(|error| error.to_string())?
                }
                Some(Err(error)) => return Err(error.to_string()),
                None => official.open(&root).map_err(|error| error.to_string())?,
            };
            Some(Servers {
                accounts: Arc::new(accounts),
                preferences,
                official,
                custom,
                review: None,
                discovery: None,
                link: None,
            })
        } else {
            None
        };
        let local = servers.is_none();
        let shell = Self {
            servers: std::sync::Mutex::new(servers),
            api: RwLock::default(),
            cache,
            transition: Default::default(),
        };
        if local {
            shell.install(
                Database::open(&root.join("nuvio.db")).map_err(|error| error.to_string())?,
                shell.cache.clone(),
            )?;
        }
        Ok(shell)
    }

    /// A local-mode shell (no account service): an active account backed by `root/nuvio.db`.
    #[cfg(test)]
    pub(crate) fn open_local(root: PathBuf, cache: PathBuf) -> Result<Self, String> {
        Self::from_config(root, cache, None)
    }

    #[cfg(test)]
    pub(crate) fn sign_out_for_tests(&self) {
        self.disconnect(|| {});
    }

    pub fn active(&self) -> Option<Arc<ApiState>> {
        self.api.read().expect("API lock").clone()
    }

    fn install(&self, database: Database, cache: PathBuf) -> Result<(), String> {
        let http = api::http_client(false).map_err(|error| error.to_string())?;
        // SEC-04: images may reach loopback/LAN only on a configured addon or media server host.
        let guard = nuvio_net::target_guard::LocalTargetGuard::new();
        let images = nuvio_net::ImageCache::new(http.clone(), cache, nuvio_net::DEFAULT_IMAGE_CACHE_BYTES)
            .and_then(|images| images.with_local_target_guard(Arc::clone(&guard)))
            .map_err(|error| error.to_string())?;
        let state = Arc::new(ApiState::new(Arc::new(database), http, images));
        let weak = Arc::downgrade(&state);
        guard.set_source(Arc::new(move || {
            weak.upgrade()
                .map(|state| api::configured_local_target_urls(&state))
                .unwrap_or_default()
        }));
        *self.api.write().expect("API lock") = Some(state);
        Ok(())
    }

    fn disconnect(&self, close_player: impl FnOnce()) {
        let previous = self.api.write().expect("API lock").take();
        if let Some(api) = previous {
            api.cancel_requests();
            close_player();
        }
    }

    fn with_servers<T>(&self, action: impl FnOnce(&mut Servers) -> Result<T, String>) -> Result<T, String> {
        let mut servers = self.servers.lock().expect("server lock");
        action(servers.as_mut().ok_or("Account service not configured")?)
    }

    /// The account service without cancelling a pending link sign-in.
    pub fn accounts(&self) -> Result<Arc<Accounts>, String> {
        self.with_servers(|servers| Ok(servers.accounts.clone()))
    }

    pub(crate) fn party_server(&self) -> Result<Option<PartyServerConfig>, String> {
        let mut servers = self.servers.lock().expect("server lock");
        let Some(servers) = servers.as_mut() else {
            return Ok(None);
        };
        let server = servers.selected();
        Ok(Some(PartyServerConfig {
            backend_url: server.url().to_owned(),
            publishable_key: server.publishable_key().to_owned(),
            supports_watch_party: server.supports_watch_party(),
            custom: servers.custom.is_some(),
        }))
    }

    fn configured(&self) -> Result<Arc<Accounts>, String> {
        self.with_servers(|servers| {
            servers.cancel();
            Ok(servers.accounts.clone())
        })
    }

    async fn status(&self, app: &AppHandle) -> Result<Status, String> {
        // Runs when the session was lost inside `Accounts` (a rejected refresh): its tables are
        // already wiped, so only the app-level state is cleared (`resetAfterLostSession`).
        let status = self
            .restore(|| {
                crate::account_wipe::clear_local_account_state(app, None);
                app.state::<PlayerHost>().close(app, "sign-out");
            })
            .await;
        // A session lost here, also at startup (`AuthRepository.initialize` → `resetAfterLostSession`),
        // runs the device-file half of the wipe once.
        if self
            .accounts()
            .is_ok_and(|accounts| accounts.take_ended_session())
        {
            crate::account_wipe::wipe_device_data(app).await;
        }
        status
    }

    /// `DesktopStorage.wipe` deletes `server_configuration`: the next launch uses the official
    /// server, while this process keeps the server it runs on (`ServerConfiguration` in memory).
    pub(crate) fn forget_custom_server(&self) {
        if let Some(servers) = self.servers.lock().expect("server lock").as_ref()
            && let Err(error) = servers.preferences.remove_setting("custom_server")
        {
            log::warn!("cannot forget the custom server: {error}");
        }
    }

    async fn restore(&self, close_player: impl FnOnce()) -> Result<Status, String> {
        let connection = self.servers.lock().expect("server lock").as_ref().map(|servers| {
            (
                servers.accounts.clone(),
                servers.custom.as_ref().map(|server| server.url().to_owned()),
                servers.selected().supports_link(),
            )
        });
        let Some((accounts, custom, link)) = connection else {
            return Ok(Status {
                scope: None,
                configured: false,
                custom: None,
                link: false,
                user: None,
                notice: false,
                expires_in: None,
                retrying: false,
            });
        };
        let result = accounts.refresh_if_due().await;
        let user = accounts.current_user().await;
        if let Some(user) = &user {
            if self.active().is_none() {
                let database = accounts
                    .with_account_data(user, Database::session_handle)
                    .await
                    .map_err(|error| error.to_string())?;
                let cache_id = database
                    .get_or_init_setting("account.cache_id", |value| {
                        value
                            .and_then(|id| uuid::Uuid::parse_str(id).ok())
                            .unwrap_or_else(uuid::Uuid::new_v4)
                            .to_string()
                    })
                    .map_err(|error| error.to_string())?;
                let device = if user.is_anonymous {
                    None
                } else {
                    Device::current(&database, env!("CARGO_PKG_VERSION")).ok()
                };
                remove_previous_image_caches(&self.cache, &cache_id);
                self.install(database, self.cache.join(cache_id))?;
                if let Some(device) = device {
                    let accounts = accounts.clone();
                    tauri::async_runtime::spawn(async move {
                        accounts.register_if_authenticated(&device, false).await;
                    });
                }
            }
        } else {
            self.disconnect(close_player);
            if let Err(error) = &result
                && *error != AuthError::Expired
            {
                return Err(error.to_string());
            }
        }
        let scope = self.active().and_then(|api| {
            api.images()
                .dir()
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        });
        let retry = result.is_err();
        Ok(Status {
            scope,
            configured: true,
            custom,
            link,
            user,
            notice: accounts.signed_out_notice().await,
            expires_in: if retry {
                Some(nuvio_net::DEFAULT_TIMEOUT.as_secs())
            } else {
                accounts
                    .expires_in()
                    .await
                    .map(|duration| duration.as_secs().max(1))
            },
            retrying: retry,
        })
    }
}

/// Each account session caches images under its own `account.cache_id`, which a sign-out
/// clears. Upstream keeps one bounded image cache, so the folders of earlier sessions are removed
/// when a session starts; only folders named by a cache id are touched.
fn remove_previous_image_caches(root: &std::path::Path, current: &str) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name != current
            && uuid::Uuid::parse_str(name).is_ok_and(|id| id.to_string() == name)
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
            && let Err(error) = std::fs::remove_dir_all(entry.path())
        {
            log::warn!("cannot remove a previous image cache: {error}");
        }
    }
}

#[tauri::command]
pub async fn auth_status(app: AppHandle, shell: State<'_, Shell>) -> Result<Status, String> {
    let _guard = shell.transition.lock().await;
    status_and_sync(&app, &shell).await
}

async fn status_and_sync(app: &AppHandle, shell: &Shell) -> Result<Status, String> {
    let status = shell.status(app).await?;
    crate::audiosync::sync_shell_from_api(app);
    crate::membership::spawn_access_refresh(app);
    crate::party::on_auth_changed(app).await;
    Ok(status)
}

#[tauri::command]
pub async fn auth_submit(
    app: AppHandle,
    shell: State<'_, Shell>,
    email: String,
    password: String,
    signup: bool,
) -> Result<Status, String> {
    let _guard = shell.transition.lock().await;
    let accounts = shell.configured().map_err(|error| {
        log::warn!("email sign-in or sign-up failed: {error}");
        String::new()
    })?;
    if email.trim().is_empty() || password.encode_utf16().count() < 6 {
        // The form never submits these (`AuthScreen` checks the same); the generic message.
        return Err(String::new());
    }
    let result = if signup {
        accounts.sign_up(&email, &password).await.map(|_| ())
    } else {
        accounts.sign_in(&email, &password).await.map(|_| ())
    };
    result.map_err(|error| submit_failure(signup, error))?;
    status_and_sync(&app, &shell).await
}

/// `signInWithEmail` / `signUpWithEmail` failures. Upstream logs the exception (`log.e(e)`); this
/// logs only a reason (never the e-mail, the password, tokens or the service address). The error
/// is the text the form shows: the server's description (`safeAuthErrorDescription()`), or empty
/// for the generic `auth_sign_in_failed` / `auth_sign_up_failed` (a network failure, a rejection
/// without a description, an unreadable answer).
fn submit_failure(signup: bool, error: AuthError) -> String {
    let action = if signup { "sign-up" } else { "sign-in" };
    log::warn!("email {action} failed: {}", submit_failure_reason(&error));
    match error {
        AuthError::RejectedDetail(_, description) => description,
        _ => String::new(),
    }
}

fn submit_failure_reason(error: &AuthError) -> String {
    match error {
        AuthError::Transport => "network error, the account service did not answer".to_owned(),
        AuthError::Rejected(status) => format!("rejected with HTTP {status}, no description"),
        AuthError::RejectedDetail(status, _) => {
            format!("rejected with HTTP {status} and a server description")
        }
        other => other.to_string(),
    }
}

#[tauri::command]
pub async fn auth_guest(app: AppHandle, shell: State<'_, Shell>) -> Result<Status, String> {
    let _guard = shell.transition.lock().await;
    shell
        .configured()?
        .sign_in_anonymously()
        .await
        .map_err(|error| error.to_string())?;
    status_and_sync(&app, &shell).await
}

#[tauri::command]
pub async fn auth_sign_out(app: AppHandle, shell: State<'_, Shell>) -> Result<(), String> {
    let _guard = shell.transition.lock().await;
    let accounts = shell.configured()?;
    crate::account_wipe::clear_local_account_state(&app, shell.active().as_deref());
    shell.disconnect(|| {
        app.state::<PlayerHost>().close(&app, "sign-out");
    });
    let result = accounts.sign_out().await.map_err(|error| error.to_string());
    // `signOut`: after the remote sign-out, whatever its result, `LocalAccountDataCleaner.wipe`.
    if accounts.take_ended_session() {
        crate::account_wipe::wipe_device_data(&app).await;
    }
    crate::party::on_auth_changed(&app).await;
    crate::audiosync::sync_shell_from_api(&app);
    result
}

#[tauri::command]
pub async fn auth_delete_account(app: AppHandle, shell: State<'_, Shell>) -> Result<(), String> {
    let _guard = shell.transition.lock().await;
    let accounts = shell.configured()?;
    accounts
        .delete_account()
        .await
        .map_err(|error| error.to_string())?;
    // The account tables are already wiped, so only the app-level state is left
    // (`deleteAccount` runs the same `LocalAccountDataCleaner.wipe` as a sign-out).
    crate::account_wipe::clear_local_account_state(&app, None);
    shell.disconnect(|| {
        app.state::<PlayerHost>().close(&app, "delete-account");
    });
    if accounts.take_ended_session() {
        crate::account_wipe::wipe_device_data(&app).await;
    }
    crate::party::on_auth_changed(&app).await;
    crate::audiosync::sync_shell_from_api(&app);
    Ok(())
}

#[tauri::command]
pub async fn auth_link(
    app: AppHandle,
    shell: State<'_, Shell>,
    id: String,
    updates: tauri::ipc::Channel<LinkStatus>,
) -> Result<Status, String> {
    let token = CancellationToken::new();
    let link = {
        let _guard = shell.transition.lock().await;
        if shell.active().is_some() {
            return Err(AuthError::ActiveSession.to_string());
        }
        shell.with_servers(|servers| {
            if !servers.selected().supports_link() {
                return Err("Link sign-in unavailable".into());
            }
            servers.cancel();
            let link = servers
                .accounts
                .device_link(servers.custom.is_some())
                .map_err(|error| error.to_string())?;
            servers.link = Some((id.clone(), token.clone()));
            Ok(link)
        })?
    };
    let result = tokio::select! {
        _ = token.cancelled() => return Err("Cancelled".into()),
        result = link.run(|status| updates.send(status).map_err(|_| AuthError::Transport)) => result,
    };
    let _guard = shell.transition.lock().await;
    let accounts = shell.with_servers(|servers| {
        if token.is_cancelled() {
            return Err("Cancelled".into());
        }
        servers.link = None;
        Ok(servers.accounts.clone())
    })?;
    let grant = result.map_err(|error| error.to_string())?;
    accounts
        .accept_link(grant)
        .await
        .map_err(|error| error.to_string())?;
    status_and_sync(&app, &shell).await
}

#[tauri::command]
pub fn auth_cancel_link(shell: State<'_, Shell>, id: String) -> Result<(), String> {
    shell.with_servers(|servers| {
        if servers.link.as_ref().is_some_and(|(active, _)| active == &id) {
            servers.cancel();
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn auth_discover(shell: State<'_, Shell>, url: String) -> Result<(String, String), String> {
    let id = uuid::Uuid::new_v4().to_string();
    let (official, active_custom) = shell.with_servers(|servers| {
        servers.discovery = Some(id.clone());
        servers.review = None;
        Ok((servers.official.clone(), servers.custom.is_some()))
    })?;
    let server = official
        .discover(&url, env!("CARGO_PKG_VERSION"), active_custom)
        .await?;
    let backend = server.url().to_owned();
    shell.with_servers(|servers| {
        if servers.discovery.as_ref() != Some(&id) {
            return Err("Cancelled".into());
        }
        servers.review = Some((id.clone(), server));
        Ok((id, backend))
    })
}

#[tauri::command]
pub async fn auth_switch(
    app: AppHandle,
    shell: State<'_, Shell>,
    review: Option<String>,
) -> Result<Status, String> {
    let _guard = shell.transition.lock().await;
    shell.with_servers(|servers| {
        servers.cancel();
        if review.is_some() && !nuvio_core::app_feature_policy::DESKTOP.custom_server_connections_enabled {
            return Err("Custom server connections are disabled.".into());
        }
        let custom = match review {
            None => None,
            Some(id) => Some(
                servers
                    .review
                    .as_ref()
                    .filter(|(current, _)| *current == id)
                    .ok_or("Check the server again.")?
                    .1
                    .clone(),
            ),
        };
        let accounts = Arc::get_mut(&mut servers.accounts)
            .ok_or_else(|| nuvio_core::ui_text::marker("server_error_restart"))?;
        accounts
            .switch(
                custom.as_ref().unwrap_or(&servers.official),
                &servers.preferences,
                custom.is_some(),
            )
            .map_err(|error| server_switch_error(&error))?;
        servers.custom = custom;
        servers.discovery = None;
        servers.review = None;
        Ok(())
    })?;
    status_and_sync(&app, &shell).await
}

/// `serverSwitchError` (`ServerConnectionDialogs.kt`): the session could not be cleared
/// (`ServerSwitchFailure.SessionClear`), the server could not be saved (`Save`), or the account
/// service could not restart on it (`Restart`).
fn server_switch_error(error: &AuthError) -> String {
    nuvio_core::ui_text::marker(match error {
        AuthError::ActiveSession => "server_error_session_clear",
        AuthError::Storage => "server_error_save",
        _ => "server_error_restart",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_failures_show_only_the_server_description() {
        let detail = AuthError::RejectedDetail(400, "Invalid login credentials".into());
        assert_eq!(submit_failure(false, detail), "Invalid login credentials");
        for error in [
            AuthError::Transport,
            AuthError::Rejected(500),
            AuthError::InvalidResponse,
            AuthError::Configuration,
        ] {
            assert_eq!(submit_failure(false, error), "", "generic message");
        }
        assert_eq!(
            submit_failure_reason(&AuthError::RejectedDetail(400, "private text".into())),
            "rejected with HTTP 400 and a server description"
        );
        assert_eq!(
            submit_failure_reason(&AuthError::Transport),
            "network error, the account service did not answer"
        );
        assert_eq!(
            submit_failure_reason(&AuthError::Rejected(503)),
            "rejected with HTTP 503, no description"
        );
    }

    #[tokio::test]
    async fn local_startup_keeps_the_existing_database() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let shell = Shell::from_config(root.into(), root.join("cache"), None).unwrap();
        assert!(!shell.restore(|| panic!()).await.unwrap().configured);
        assert!(shell.active().is_some());
        assert!(root.join("nuvio.db").exists());
        assert!(!root.join("account.db").exists());
    }

    #[tokio::test]
    async fn guest_sessions_gate_commands_and_rotate_caches() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = Some(Server::official(
            "https://example.invalid".into(),
            "fixture".into(),
        ));
        let shell = Shell::from_config(root.into(), root.join("cache"), config).unwrap();
        let accounts = shell.configured().unwrap();
        assert!(shell.restore(|| panic!()).await.unwrap().user.is_none());
        assert!(shell.active().is_none());
        accounts.sign_in_anonymously().await.unwrap();
        let first = shell.restore(|| panic!()).await.unwrap();
        assert!(first.scope.is_some());
        assert!(first.user.unwrap().is_anonymous);
        assert_eq!(shell.restore(|| panic!()).await.unwrap().scope, first.scope);
        let mut closed = false;
        shell.disconnect(|| closed = true);
        accounts.sign_out().await.unwrap();
        assert!(closed && shell.active().is_none());
        accounts.sign_in_anonymously().await.unwrap();
        assert_ne!(shell.restore(|| panic!()).await.unwrap().scope, first.scope);
        assert!(!root.join("nuvio.db").exists());
    }

    /// Destructive-ops audit DEL-10: the next session removes the previous session's image cache
    /// folder (one cache at a time, like upstream's single cache). The data-root files of
    /// DEL-05/DEL-06 are covered by `account_wipe::tests`.
    #[tokio::test]
    async fn a_new_session_drops_the_previous_image_cache() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = Some(Server::official(
            "https://example.invalid".into(),
            "fixture".into(),
        ));
        let shell = Shell::from_config(root.into(), root.join("cache"), config).unwrap();
        let accounts = shell.configured().unwrap();
        accounts.sign_in_anonymously().await.unwrap();
        let first = shell.restore(|| panic!()).await.unwrap().scope.unwrap();
        let first_cache = root.join("cache").join(&first);
        std::fs::create_dir_all(&first_cache).unwrap();
        std::fs::write(first_cache.join("poster"), b"image").unwrap();
        let unrelated = root.join("cache").join("shared-fonts");
        std::fs::create_dir_all(&unrelated).unwrap();
        shell.disconnect(|| {});
        accounts.sign_out().await.unwrap();
        accounts.sign_in_anonymously().await.unwrap();
        let second = shell.restore(|| panic!()).await.unwrap().scope.unwrap();
        assert_ne!(first, second);
        assert!(!first_cache.exists());
        assert!(root.join("cache").join(&second).exists());
        assert!(unrelated.exists());
    }

    #[tokio::test]
    async fn switching_profiles_scopes_settings_and_primary_addons() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = Some(Server::official(
            "https://example.invalid".into(),
            "fixture".into(),
        ));
        let shell = Shell::from_config(root.into(), root.join("cache"), config).unwrap();
        let accounts = shell.configured().unwrap();
        accounts.sign_in_anonymously().await.unwrap();
        shell.restore(|| panic!()).await.unwrap();
        for (name, primary) in [("Main", false), ("Kids", true)] {
            accounts
                .save_profile(nuvio_sync::ProfileDraft {
                    profile_index: None,
                    name: name.into(),
                    avatar_color_hex: "#1E88E5".into(),
                    avatar_id: None,
                    avatar_url: None,
                    profile_background_id: None,
                    profile_background_url: None,
                    uses_primary_addons: primary,
                })
                .await
                .unwrap();
        }
        let api = shell.active().unwrap();
        api.set_setting("theme.key", "main").unwrap();
        let (state, active) = accounts.switch_profile(2).await.unwrap();
        api.set_profile(active, state.addon_profile(active));
        assert_eq!((api.profile(), api.addon_profile()), (2, 1));
        assert!(api.get_setting("theme.key").unwrap().is_none());
        api.set_setting("theme.key", "kids").unwrap();
        let (state, active) = accounts.switch_profile(1).await.unwrap();
        api.set_profile(active, state.addon_profile(active));
        assert_eq!(api.get_setting("theme.key").unwrap().as_deref(), Some("main"));
        assert_eq!((api.profile(), api.addon_profile()), (1, 1));
    }

    fn custom_server(url: &str) -> Server {
        serde_json::from_value(serde_json::json!({
            "backend_url": url,
            "publishable_key": "fixture"
        }))
        .unwrap()
    }

    fn official_config() -> Option<Server> {
        Some(Server::official(
            "https://example.invalid".into(),
            "fixture".into(),
        ))
    }

    /// Review RDEL-02: `wipe_device_data` forgets `custom_server` while this process keeps running
    /// on the custom server, so the next sign-in is saved under the custom endpoint (what
    /// `Accounts::accept_session` stores). The next launch opens the official server normally:
    /// that session is lost (signed-out notice, device wipe requested), never a failed `setup`.
    #[tokio::test]
    async fn a_new_session_on_the_forgotten_custom_server_still_lets_the_next_launch_start() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        Database::open(&root.join("server.db"))
            .unwrap()
            .set_setting(
                "custom_server",
                &serde_json::to_string(&Some(custom_server("https://custom.invalid"))).unwrap(),
            )
            .unwrap();
        let shell = Shell::from_config(root.into(), root.join("cache"), official_config()).unwrap();
        assert!(shell.party_server().unwrap().unwrap().custom);
        // The device-file wipe after the session ended.
        shell.forget_custom_server();
        assert!(shell.party_server().unwrap().unwrap().custom);
        // The user signs in again on the server the app still uses.
        Database::open(&root.join("account.db"))
            .unwrap()
            .replace_session(
                r#"{"Remote":{"endpoint":"https://custom.invalid","id":"account","email":null}}"#,
                true,
            )
            .unwrap();
        drop(shell);
        let next = Shell::from_config(root.into(), root.join("cache"), official_config())
            .expect("the next launch starts");
        assert!(!next.party_server().unwrap().unwrap().custom);
        let accounts = next.accounts().unwrap();
        assert!(accounts.signed_out_notice().await);
        assert_eq!(accounts.current_user().await, None);
        assert!(accounts.take_ended_session());
    }

    /// `ServerConfigurationStorage.loadCustom`: an unreadable custom server configuration, or one
    /// the account service refuses, starts on the official server instead of failing `setup`.
    #[tokio::test]
    async fn an_unusable_custom_server_configuration_starts_on_the_official_server() {
        for stored in [
            "{not json".to_owned(),
            serde_json::to_string(&Some(custom_server("http://insecure.invalid"))).unwrap(),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            Database::open(&root.join("server.db"))
                .unwrap()
                .set_setting("custom_server", &stored)
                .unwrap();
            let shell = Shell::from_config(root.into(), root.join("cache"), official_config())
                .expect("the launch starts");
            assert!(!shell.party_server().unwrap().unwrap().custom, "{stored}");
            assert!(shell.accounts().is_ok());
        }
    }

    /// DEL-10: a link named like a cache id is neither followed nor removed, so its target outside
    /// the image cache survives; a non-canonical id and the current one are kept.
    #[cfg(windows)]
    #[test]
    fn previous_image_caches_never_follow_links() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("images");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.bin"), b"outside").unwrap();
        let current = uuid::Uuid::new_v4().to_string();
        let previous = uuid::Uuid::new_v4().to_string();
        let upper = uuid::Uuid::new_v4().to_string().to_uppercase();
        for name in [&current, &previous, &upper] {
            std::fs::create_dir_all(cache.join(name)).unwrap();
            std::fs::write(cache.join(name).join("poster"), b"image").unwrap();
        }
        let linked = cache.join(uuid::Uuid::new_v4().to_string());
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&linked)
            .arg(&outside)
            .output();
        assert!(
            made.is_ok_and(|output| output.status.success()),
            "mklink /J failed"
        );
        remove_previous_image_caches(&cache, &current);
        assert!(cache.join(&current).join("poster").exists());
        assert!(!cache.join(&previous).exists());
        assert!(cache.join(&upper).exists());
        assert_eq!(std::fs::read(outside.join("keep.bin")).unwrap(), b"outside");
    }

    #[test]
    fn server_switch_failures_use_the_upstream_texts() {
        assert_eq!(
            server_switch_error(&AuthError::ActiveSession),
            nuvio_core::ui_text::marker("server_error_session_clear")
        );
        assert_eq!(
            server_switch_error(&AuthError::Storage),
            nuvio_core::ui_text::marker("server_error_save")
        );
        assert_eq!(
            server_switch_error(&AuthError::Configuration),
            nuvio_core::ui_text::marker("server_error_restart")
        );
    }
}
