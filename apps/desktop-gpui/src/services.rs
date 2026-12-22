//! Native application adapter. Stores are the same SQLite databases as the Tauri client.
//! No Tauri or renderer types; production never uses a test fixture or the Compose data folder.
pub(crate) mod addon_config;
pub(crate) mod calendar;
pub(crate) mod cloud_library;
pub(crate) mod comments;
pub(crate) mod continue_watching;
pub(crate) mod debrid;
pub(crate) mod details;
pub(crate) mod engine;
pub(crate) mod external_player;
pub(crate) mod hero_preview;
pub(crate) mod home;
pub(crate) mod last_link;
pub(crate) mod library;
pub(crate) mod library_events;
pub(crate) mod media_servers;
pub(crate) mod membership;
pub(crate) mod meta_layout;
pub(crate) mod party;
pub(crate) mod people;
pub(crate) mod plugin_inventory;
mod plugins;
pub(crate) mod poster;
pub(crate) mod ratings;
pub(crate) mod resume_launch;
pub(crate) mod catalog_settings;
pub(crate) mod saved_movie_watch;
pub(crate) mod settings;
pub(crate) mod shuffle;
pub(crate) mod stream_policy;
pub(crate) mod stream_search;
pub(crate) mod sync;
pub(crate) mod tracking_cache;
pub(crate) mod tracking_playback;
pub(crate) mod usenet;
use futures::{StreamExt, stream};
use nuvio_addons::{AddonClient, AddonRepository, CatalogRequest};
use nuvio_core::{
    PlayerPlaybackSnapshot,
    addons::{AddonCatalog, AddonManifest, ManagedAddon},
    library::LibraryItem,
    meta::{MetaDetails, MetaPreview},
    paths::{HostOs, app_dir},
    streams::StreamItem,
};
use nuvio_net::{HttpClient, NetConfig};
use nuvio_storage::Database;
use nuvio_sync::{Accounts, ProfileState, Server};
use nuvio_trackers::progress::resolve_stream_resume_state;
use nuvio_trackers::{StreamResumeState, WatchProgressPlaybackSession, WatchProgressState, WatchedState};
use std::{
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
pub type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
const CONTROLLER_PREF: &str = "gpui_physical_controller_enabled";
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// Same base-directory choice as the shipping Tauri client on each OS.
pub(crate) fn app_data_root() -> Result<std::path::PathBuf> {
    let os = HostOs::current();
    let base = match os {
        HostOs::Linux => dirs::config_dir(),
        HostOs::MacOs | HostOs::Windows => dirs::data_dir(),
    }
    .ok_or("Cannot locate your application data folder.")?;
    Ok(app_dir(&base, os))
}
/// An app that was just closed can still be sending its last changes (`settle_accounts`), and holds
/// the account's files until then.
fn wait_for_previous(root: &Path) {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
    let Ok(lock) = std::fs::File::options()
        .write(true)
        .open(root.join("account.lock"))
    else {
        return;
    };
    let start = std::time::Instant::now();
    while matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)) && start.elapsed() < LIMIT {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
#[derive(Clone)]
pub enum Host {
    Local(Arc<Database>),
    Cloud(Arc<Accounts>),
}
impl Host {
    pub fn open() -> Result<Self> {
        let root = app_data_root()?;
        let cache = dirs::cache_dir().map(|cache| app_dir(&cache, HostOs::current()));
        let protection = nuvio_secret_store::prepare_os_storage(&root, cache.as_deref()).map_err(err)?;
        Self::configured_with_protection(
            &root,
            option_env!("SUPABASE_URL").unwrap_or(""),
            option_env!("SUPABASE_ANON_KEY").unwrap_or(""),
            protection,
        )
    }
    #[cfg(all(test, feature = "offscreen-fixtures"))]
    pub(crate) fn configured(root: &Path, url: &str, key: &str) -> Result<Self> {
        // The caller supplies a disposable root. Production cannot enter this initializer.
        let protection = nuvio_secret_store::prepare_storage(root, None, |_| {
            Ok(nuvio_secret_store::DataKey {
                bytes: [0x53; 32],
                source: nuvio_secret_store::KeySource::SecretService,
                created: false,
                replaced: false,
            })
        })
        .map_err(err)?;
        Self::configured_with_protection(root, url, key, protection)
    }

    fn configured_with_protection(
        root: &Path,
        url: &str,
        key: &str,
        protection: nuvio_storage::secrets::SecretProtection,
    ) -> Result<Self> {
        wait_for_previous(root);
        match (url.is_empty(), key.is_empty()) {
            (true, true) => Ok(Self::Local(Arc::new(
                Database::open_with_protection(&root.join("nuvio.db"), protection).map_err(err)?,
            ))),
            (false, false) => {
                let official = Server::official(url.into(), key.into())
                    .with_fallback(option_env!("SUPABASE_FALLBACK_URL").unwrap_or(""))
                    .map_err(err)?;
                let prefs = Database::open_with_protection(&root.join("server.db"), protection.clone())
                    .map_err(err)?;
                let selected = if nuvio_core::app_feature_policy::DESKTOP.custom_server_connections_enabled {
                    prefs
                        .get_setting("custom_server")
                        .map_err(err)?
                        .and_then(|v| serde_json::from_str::<Server>(&v).ok())
                } else {
                    None
                };
                let server = selected.as_ref().unwrap_or(&official);
                let mut accounts = server.open_with_protection(root, protection).map_err(err)?;
                accounts.configure_device_link(server.supports_link(), selected.is_some());
                Ok(Self::Cloud(Arc::new(accounts)))
            }
            _ => Err("The account service configuration is incomplete.".into()),
        }
    }
    pub async fn restore(&self) -> Result<bool> {
        match self {
            Self::Local(_) => Ok(true),
            Self::Cloud(a) => {
                a.refresh_if_due().await.map_err(err)?;
                Ok(a.current_user().await.is_some())
            }
        }
    }
    pub async fn profiles(&self) -> Result<ProfileState> {
        match self {
            Self::Local(_) => Ok(ProfileState::default()),
            Self::Cloud(a) => a.pull_profiles().await.map_err(err),
        }
    }
    pub async fn select(&self, index: i32, pin: &str) -> Result<Data> {
        let (db, addon, plugin_profile) = match self {
            Self::Local(db) if index == 1 => (db.clone(), 1, 1),
            Self::Local(_) => return Err("Invalid local profile.".into()),
            Self::Cloud(a) => {
                let state = a.profile_state().await.map_err(err)?;
                let profile = state
                    .profiles
                    .iter()
                    .find(|p| p.profile_index == index)
                    .ok_or("Profile no longer available.")?;
                let locked = profile.pin_enabled
                    || a.pull_profile_locks()
                        .await
                        .iter()
                        .any(|p| p.profile_index == index && p.pin_enabled);
                if locked && (pin.is_empty() || !a.verify_pin(index, pin).await.map_err(err)?.unlocked) {
                    return Err("Profile PIN required or incorrect.".into());
                }
                let (state, active) = a.switch_profile(index).await.map_err(err)?;
                if active != index {
                    return Err("Profile changed. Please select it again.".into());
                }
                let effective = state.profiles.iter().find(|p| p.profile_index == active);
                let plugin_profile = nuvio_core::plugins::effective_plugin_profile(
                    active,
                    effective.is_some_and(|p| !p.id.is_empty()),
                    effective.is_some_and(|p| p.uses_primary_plugins),
                );
                let user = a.current_user().await.ok_or("Sign in again.")?;
                (
                    Arc::new(
                        a.with_account_data(&user, Database::session_handle)
                            .await
                            .map_err(err)?,
                    ),
                    state.addon_profile(active),
                    plugin_profile,
                )
            }
        };
        let cache = dirs::cache_dir().ok_or("Cannot locate the application cache.")?;
        let mut dir = app_dir(&cache, HostOs::current()).join("images");
        if matches!(self, Self::Cloud(_)) {
            let id = db
                .get_or_init_setting("account.cache_id", |old| {
                    old.and_then(|id| uuid::Uuid::parse_str(id).ok())
                        .unwrap_or_else(uuid::Uuid::new_v4)
                        .to_string()
                })
                .map_err(err)?;
            dir = dir.join(id);
        }
        let dir = dir.join(format!("profile-{index}"));
        let mut data = Data::new(db, index, addon)?;
        data.plugin_profile = plugin_profile;
        let database = Arc::downgrade(&data.db);
        let guard = nuvio_net::target_guard::LocalTargetGuard::with_source(Arc::new(move || {
            let Some(db) = database.upgrade() else {
                return Vec::new();
            };
            let addons = db.load_addons(addon).unwrap_or_default();
            let addons = addons.into_iter().filter(|a| a.enabled);
            addons
                .map(|a| a.manifest_url)
                .chain(media_servers::home::addresses(&db, index))
                .collect()
        }));
        data.images = Some(
            nuvio_net::ImageCache::new(
                HttpClient::new(NetConfig::default()).map_err(err)?,
                dir,
                nuvio_net::DEFAULT_IMAGE_CACHE_BYTES,
            )
            .and_then(|cache| cache.with_local_target_guard(guard))
            .map_err(err)?,
        );
        Ok(data)
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Appearance {
    pub layout: nuvio_core::settings::DesktopNavigationLayout,
    pub style: nuvio_core::settings::NavBarStyle,
    pub amoled: bool,
    pub glow: bool,
}
impl Appearance {
    fn load(db: &Database, profile: i32) -> Result<Self> {
        let read = |k| {
            db.get_setting(&nuvio_storage::profile_setting_key(k, profile))
                .map_err(err)
        };
        Ok(Self {
            layout: nuvio_core::settings::DesktopNavigationLayout::from_name(
                read("desktop_navigation_layout")?.as_deref(),
            ),
            style: nuvio_core::settings::NavBarStyle::from_key(read("nav_bar_style")?.as_deref()),
            glow: read("nav_bar_glow_enabled")?.as_deref() != Some("false"),
            amoled: read("theme.amoled")?.as_deref() == Some("true"),
        })
    }
}
#[derive(Clone)]
pub struct Data {
    pub(crate) metadata: people::MetadataClient,
    pub(crate) controller_enabled: bool,
    pub(crate) meta_screen: nuvio_core::meta_screen::MetaScreenSettings,
    pub(crate) poster: nuvio_core::poster::PosterCardStyle,
    pub theme: settings::ThemeProfile,
    pub engines: engine::EngineAccess,
    pub appearance: Appearance,
    pub db: Arc<Database>,
    pub profile: i32,
    addon_profile: i32,
    plugin_profile: i32,
    pub client: AddonClient,
    pub images: Option<nuvio_net::ImageCache>,
    poster_membership: Arc<std::sync::RwLock<std::collections::HashSet<String>>>,
    poster_watched: Arc<std::sync::RwLock<poster::WatchedPosters>>,
    pub(crate) card_depth: poster::CardDepth,
    debrid: debrid::Debrid,
    searches: stream_search::Sessions,
    shuffle: shuffle::Shuffles,
}
#[derive(Clone)]
pub struct Catalog {
    pub manifest: AddonManifest,
    pub entry: AddonCatalog,
}
#[derive(Clone)]
pub struct Rail {
    pub query: String,
    pub genre: Option<String>,
    pub catalog: Catalog,
    pub items: Vec<MetaPreview>,
    pub more: bool,
    pub skip: u32,
}
impl Rail {
    /// Adds the next page, without the titles already here.
    pub(crate) fn append(&mut self, page: Rail) {
        let mut seen: std::collections::HashSet<_> = self.items.iter().map(MetaPreview::stable_key).collect();
        self.items
            .extend(page.items.into_iter().filter(|m| seen.insert(m.stable_key())));
        self.more = page.more && page.skip > self.skip;
        self.skip = page.skip;
    }
}
pub struct Browse {
    pub rails: Vec<Rail>,
    pub failed: usize,
}
impl Data {
    fn new(db: Arc<Database>, profile: i32, addon_profile: i32) -> Result<Self> {
        Ok(Self {
            metadata: people::MetadataClient::new()?,
            controller_enabled: db
                .get_setting(&nuvio_storage::profile_setting_key(CONTROLLER_PREF, profile))
                .map_err(err)?
                .as_deref()
                == Some("true"),
            meta_screen: nuvio_core::meta_screen::MetaScreenSettings::decode(
                db.get_setting(&nuvio_storage::profile_setting_key(
                    nuvio_core::meta_screen::STORAGE_KEY,
                    profile,
                ))
                .map_err(err)?
                .as_deref(),
            ),
            poster: nuvio_core::poster::PosterCardStyle::decode(
                db.get_setting(&nuvio_storage::profile_setting_key("poster_card_style", profile))
                    .map_err(err)?
                    .as_deref(),
            ),
            engines: engine::EngineAccess::load(&db, profile),
            appearance: Appearance::load(&db, profile)?,
            theme: settings::ThemeProfile::load(&db, profile)?,
            poster_membership: Arc::new(std::sync::RwLock::new(
                db.load_library_membership(profile).unwrap_or_default(),
            )),
            poster_watched: Default::default(),
            card_depth: poster::CardDepth::load(&db, profile),
            db,
            images: None,
            profile,
            addon_profile,
            plugin_profile: profile,
            client: AddonClient::new(HttpClient::new(NetConfig::default()).map_err(err)?),
            debrid: debrid::Debrid::new().map_err(err)?,
            searches: Default::default(),
            shuffle: Default::default(),
        })
    }
    /// The same open profile with its saved preferences read again.
    pub(crate) fn reloaded(&self) -> Result<Self> {
        let fresh = Self::new(self.db.clone(), self.profile, self.addon_profile)?;
        Ok(Self {
            controller_enabled: fresh.controller_enabled,
            meta_screen: fresh.meta_screen,
            poster: fresh.poster,
            card_depth: fresh.card_depth,
            theme: fresh.theme,
            appearance: fresh.appearance,
            ..self.clone()
        })
    }
    pub(crate) fn set_controller_enabled(&self, enabled: bool) -> Result<bool> {
        self.db
            .set_setting(
                &nuvio_storage::profile_setting_key(CONTROLLER_PREF, self.profile),
                if enabled { "true" } else { "false" },
            )
            .map_err(err)?;
        Ok(enabled)
    }
    pub fn set_appearance(&self, key: &str, value: &str) -> Result<Appearance> {
        if !matches!(
            (key, value),
            ("desktop_navigation_layout", "Sidebar" | "TopBar")
                | ("nav_bar_style", "adaptive" | "expanded" | "compact")
                | ("theme.amoled", "true" | "false")
        ) {
            return Err("Unknown appearance setting.".into());
        }
        self.db
            .set_setting(&nuvio_storage::profile_setting_key(key, self.profile), value)
            .map_err(err)?;
        Appearance::load(&self.db, self.profile)
    }
    pub fn addons(&self) -> AddonRepository {
        AddonRepository::new(self.db.clone(), self.addon_profile)
    }
    pub fn addon_list(&self) -> Result<Vec<ManagedAddon>> {
        self.addons().load().map_err(err)
    }
    pub fn own_addons(&self) -> Result<()> {
        if self.profile != self.addon_profile {
            Err("Manage inherited addons from the primary profile.".into())
        } else {
            Ok(())
        }
    }
    pub fn catalogs(&self) -> Result<Vec<Catalog>> {
        Ok(self
            .addons()
            .active_manifests()
            .map_err(err)?
            .into_iter()
            .flat_map(|m| {
                m.catalogs.clone().into_iter().map(move |e| Catalog {
                    manifest: m.clone(),
                    entry: e,
                })
            })
            .collect())
    }
    /// Every catalog Home can show, those of media servers included.
    pub(crate) fn home_sources(&self) -> Result<Vec<Catalog>> {
        let mut catalogs = self.catalogs()?;
        catalogs.append(&mut self.server_catalogs()?);
        Ok(catalogs)
    }
    pub async fn page(&self, cat: Catalog, query: &str, genre: Option<String>, skip: u32) -> Result<Rail> {
        if media_servers::home::connection(&cat).is_some() {
            return self.server_page(cat, skip).await;
        }
        // A catalog whose genre is required is requested with the genre its manifest names.
        let genre = genre.or_else(|| {
            query
                .is_empty()
                .then(|| cat.entry.required_genre_default())
                .flatten()
        });
        let req = CatalogRequest {
            genre: genre.clone(),
            search: (!query.is_empty()).then(|| query.to_string()),
            skip: (skip > 0).then_some(skip),
        };
        let p = self
            .client
            .fetch_catalog(&cat.manifest, &cat.entry, &req, None)
            .await
            .map_err(|_| "Catalog unavailable.")?;
        let more = cat.entry.supports_extra("skip") && p.raw_item_count > 0;
        Ok(Rail {
            query: query.to_owned(),
            genre,
            catalog: cat,
            skip: skip.saturating_add(p.raw_item_count.try_into().unwrap_or(u32::MAX)),
            items: p.items,
            more,
        })
    }
    pub async fn browse(&self, query: &str) -> Result<Browse> {
        let catalogs = self.catalogs()?;
        let catalogs = if query.is_empty() {
            self.home_catalogs(catalogs)?
        } else {
            catalogs
        };
        let catalogs = catalogs.into_iter().filter(|c| {
            if query.is_empty() {
                c.entry.shows_on_home()
            } else {
                c.entry.supports_extra("search")
                    && !c
                        .entry
                        .extra
                        .iter()
                        .any(|e| e.is_required && e.name != "search" && e.name != "skip")
            }
        });
        let pages: Vec<_> = stream::iter(catalogs.map(|c| self.page(c, query, None, 0)))
            .buffered(4)
            .collect()
            .await;
        let failed = pages.iter().filter(|p| p.is_err()).count();
        Ok(Browse {
            rails: pages.into_iter().flatten().collect(),
            failed,
        })
    }
    /// Whether an addon in use has details of titles like this one.
    pub(crate) fn explains(&self, kind: &str, id: &str) -> bool {
        self.addons().active_manifests().is_ok_and(|addons| {
            addons
                .iter()
                .any(|addon| addon.supports_resource("meta", kind, id))
        })
    }
    pub async fn meta(&self, kind: &str, id: &str) -> Result<MetaDetails> {
        use nuvio_engines::servers::models::ServerItemRef;
        if ServerItemRef::is_server_id(Some(id)) {
            let item = ServerItemRef::parse(Some(id)).ok_or("Invalid media server item.")?;
            let saved = self.db.is_in_library(self.profile, kind, id).map_err(err)?;
            let previous = self
                .progress()?
                .entries()
                .iter()
                .any(|entry| entry.parent_meta_id == id && entry.parent_meta_type == kind);
            if !saved && !previous && !self.engines.servers.lists(id) {
                return Err("Open the item from its media server library first.".into());
            }
            return self
                .media_server_details(&item.connection_id, &item.item_id)
                .await;
        }

        let lookup = self.metadata_lookup_id(kind, id).await;
        for m in self.addons().active_manifests().map_err(err)? {
            for query in std::iter::once(lookup.as_str()).chain((lookup != id).then_some(id)) {
                if m.supports_resource("meta", kind, query)
                    && let Ok(meta) = self.client.fetch_meta(&m, kind, query, None).await
                {
                    return Ok(self.enrich_metadata(meta, id).await);
                }
            }
        }
        self.standalone_metadata(kind, id)
            .await
            .ok_or_else(|| "No enabled source returned details for this title.".into())
    }
    pub fn library(&self) -> Result<Vec<LibraryItem>> {
        let items = self.db.load_library(self.profile).map_err(err)?;
        if let Ok(mut membership) = self.poster_membership.write() {
            *membership = items.iter().map(LibraryItem::key).collect();
        }
        Ok(items)
    }

    pub(crate) fn poster_in_library(&self, key: &str) -> bool {
        self.poster_membership
            .read()
            .is_ok_and(|membership| membership.contains(key))
    }

    pub(crate) fn set_poster_membership(&self, kind: &str, id: &str, saved: bool) {
        if let Ok(mut keys) = self.poster_membership.write() {
            let key = format!("{kind}:{id}");
            if saved {
                keys.insert(key);
            } else {
                keys.remove(&key);
            }
        }
    }
    pub fn toggle_save(&self, m: &MetaDetails) -> Result<bool> {
        if self.db.is_in_library(self.profile, &m.kind, &m.id).map_err(err)? {
            self.db
                .remove_library_item(self.profile, &m.kind, &m.id)
                .map_err(err)?;
            self.set_poster_membership(&m.kind, &m.id, false);
            Ok(false)
        } else {
            self.db
                .upsert_library_item(self.profile, &LibraryItem::from_details(m, now()))
                .map_err(err)?;
            self.set_poster_membership(&m.kind, &m.id, true);
            Ok(true)
        }
    }
    pub fn progress(&self) -> Result<WatchProgressState> {
        self.db
            .watch_progress_payload(self.profile)
            .map(|p| WatchProgressState::decode(p.as_deref()))
            .map_err(err)
    }
    pub fn resume(&self, s: &WatchProgressPlaybackSession) -> Result<StreamResumeState> {
        let p = self.progress()?.progress_for_video(
            &s.video_id,
            Some(&s.parent_meta_id),
            s.season_number,
            s.episode_number,
        );
        Ok(resolve_stream_resume_state(p.as_ref(), None, None, false))
    }
    pub fn record(&self, s: &WatchProgressPlaybackSession, p: &PlayerPlaybackSnapshot) -> Result<()> {
        if s.profile_id != self.profile {
            return Err("Profile changed.".into());
        }
        let Some(row) = s.entry_at(p.position_ms, p.duration_ms, p.ended, now()) else {
            return Ok(());
        };
        // A service that owns the finished history records the watched mark itself.
        let marks_watched = !self.watch_progress_source()?.owns_completed_history_projection();
        let row = self
            .db
            .update_watched_with_progress(self.profile, |watched, progress| {
                let mut state = WatchProgressState::decode(progress);
                let before = state.encode();
                let row = state.resolve_identity(row.clone());
                state.apply_playback(row.clone(), false);
                let after = state.encode();
                let seen = marks_watched
                    .then(|| {
                        nuvio_trackers::watched::watched_item_from_progress(&row.normalized_completion())
                    })
                    .flatten()
                    .map(|item| {
                        let mut watched = WatchedState::decode(watched);
                        watched.mark(std::slice::from_ref(&item), now());
                        watched.encode()
                    });
                (seen, (before != after).then_some(after), row)
            })
            .map_err(err)?;
        if row.clears_next_up_dismissals() {
            self.clear_next_up_dismissal(&row.parent_meta_id)?;
        }
        Ok(())
    }
    pub fn recent_enabled(&self) -> Result<bool> {
        let key = nuvio_storage::profile_setting_key("recent_searches_enabled", self.profile);
        Ok(!self
            .db
            .get_setting(&key)
            .map_err(err)?
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("false")))
    }
    pub fn set_recent(&self, enabled: bool) -> Result<bool> {
        let key = nuvio_storage::profile_setting_key("recent_searches_enabled", self.profile);
        self.db
            .set_setting(&key, if enabled { "true" } else { "false" })
            .map_err(err)?;
        Ok(enabled)
    }
    pub fn search_history(&self) -> Result<Vec<String>> {
        if !self.recent_enabled()? {
            return Ok(vec![]);
        }
        let mut history = self.db.search_history(self.profile).map_err(err)?;
        history.retain(|q| q.trim().encode_utf16().count() >= 2);
        Ok(history)
    }
    pub fn remember_search(&self, query: &str) -> Result<()> {
        if self.recent_enabled()? && query.trim().encode_utf16().count() >= 2 {
            self.db
                .add_search_query(self.profile, query, now())
                .map_err(err)?
        }
        Ok(())
    }
}
/// A provider may supply a remote URL, never a path on the user's computer.
pub fn network_source(row: &StreamItem) -> Option<&str> {
    let u = row.playable_direct_url()?;
    let parsed = url::Url::parse(u).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host().is_some()
        && !row.needs_local_debrid_resolve()
        && !row.needs_server_preparation())
    .then_some(u)
}

#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
