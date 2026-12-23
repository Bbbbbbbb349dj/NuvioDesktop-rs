//! Native selected-profile Media Servers shelf. Requests use the existing typed providers;
//! credentials and prepared URLs stay private to the repository and owned playback relay.
use super::{Data, Result, err};
use nuvio_core::{
    meta::{MetaDetails, MetaPreview},
    streams::StreamItem,
};
use nuvio_engines::servers::{
    EMBY_ID, JELLYFIN_ID, PLEX_ID, ServerConnection, ServerError, ServerFailure, ServerLibrary,
    ServerSession,
    mediabrowser::{EmbyProvider, JellyfinProvider},
    models::{
        ServerCapability, ServerItemRef, ServerMediaKind, ServerPlaybackRequest, ServerPlaybackTarget,
        ServerPlayerCapabilities, is_same_server_origin, normalize_server_address,
    },
    plex::PlexProvider,
    provider::ServerProvider,
    relay,
};
use nuvio_net::{HttpClient, NetConfig};
use nuvio_sync::installation_id;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, Weak},
};

pub(crate) mod home;

const PREFIX: &str = "server_credentials.";
const STORE_INDEX: &str = "__keys";
const DISPLAY_SOURCE: &str = "gpui-server:";
const CANDIDATE_LIMIT: usize = 160;

#[derive(Clone, Default)]
pub struct Access {
    state: Arc<Mutex<State>>,
    writes: Arc<tokio::sync::Mutex<()>>,
    download_revocation: tokio::sync::watch::Sender<()>,
}
#[derive(Default)]
struct State {
    visited: VecDeque<(String, Vec<String>)>,
    candidates: VecDeque<Choice>,
    download_leases: Vec<Weak<relay::Lease>>,
    /// The titles that rows on Home showed.
    listed: VecDeque<String>,
}
struct Choice {
    display: StreamItem,
    media: String,
    video: String,
    target: ServerPlaybackTarget,
    media_extension: Option<String>,
}
impl Access {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn recognizes(row: &StreamItem) -> bool {
        row.stream_type
            .as_deref()
            .is_some_and(|v| v.starts_with(DISPLAY_SOURCE))
            && row.addon_id == "builtin:media-server"
    }
    pub fn can_play(&self, row: &StreamItem) -> bool {
        Self::recognizes(row) && self.state().candidates.iter().any(|entry| &entry.display == row)
    }
    fn register(&self, meta: &MetaDetails) {
        let mut state = self.state();
        state.visited.retain(|(id, _)| id != &meta.id);
        state.visited.push_back((
            meta.id.clone(),
            meta.videos.iter().take(2500).map(|v| v.id.clone()).collect(),
        ));
        if state.visited.len() > 16 {
            state.visited.pop_front();
        }
    }
    fn visited(&self, media: &str, video: &str) -> bool {
        self.state()
            .visited
            .iter()
            .any(|(id, videos)| id == media && (id == video || videos.iter().any(|vid| vid == video)))
    }
    fn clear(&self) {
        let mut state = self.state();
        self.download_revocation.send_modify(|_| {});
        for lease in state.download_leases.iter().filter_map(Weak::upgrade) {
            lease.revoke();
        }
        *state = State::default();
    }
}

#[derive(Clone, Debug)]
pub struct ConnectionView {
    pub id: String,
    pub name: String,
    pub provider: &'static str,
    pub address: String,
    pub libraries: Vec<ServerLibrary>,
    pub enabled: bool,
    pub signed_in: bool,
}
pub struct Shelf {
    pub titles: Vec<MetaPreview>,
    pub connection: String,
    pub library: String,
    pub next: Option<usize>,
}
/// What a server found of one kind.
pub struct SearchSection {
    pub connection: String,
    pub name: String,
    pub kind: ServerMediaKind,
    pub items: Vec<MetaPreview>,
}

fn text(raw: &str, secret: &str) -> String {
    let stripped = nuvio_engines::usenet::urls::redact_urls(raw);
    let known = if secret.is_empty() {
        stripped
    } else {
        stripped.replace(secret, "[hidden]")
    };
    known
        .chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .take(4096)
        .collect()
}
fn connection_key(profile: i32) -> String {
    format!("profile.{profile}.connections")
}
fn credential_key(reference: &str) -> String {
    format!("credential.{reference}")
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn address(raw: &str) -> Result<String> {
    if raw.contains("://") && !raw.starts_with("https://") && !raw.starts_with("http://") {
        return Err("Enter an HTTP or HTTPS media server address.".into());
    }
    let base = normalize_server_address(raw).map_err(|_| "Enter a valid server address.")?;
    if !is_same_server_origin(&base, &base) {
        return Err(
            "Enter a server address without embedded credentials, query parameters or fragments.".into(),
        );
    }
    Ok(base)
}
/// What the app says about a failure, in English and as `ServerMessages.kt` names it.
const FAILURES: [(ServerFailure, &str, &str); 5] = [
    (
        ServerFailure::AuthRequired,
        "The server requires a new sign-in.",
        "servers_failure_auth",
    ),
    (
        ServerFailure::Forbidden,
        "This server account does not allow that operation.",
        "servers_error_forbidden",
    ),
    (
        ServerFailure::NotFound,
        "The requested server source does not exist.",
        "servers_failure_not_found",
    ),
    (
        ServerFailure::Unreachable,
        "Could not reach the configured server. Check its address.",
        "servers_failure_unreachable",
    ),
    (
        ServerFailure::Unsupported,
        "This server version or playback mode is not supported.",
        "servers_failure_unsupported",
    ),
];
fn safe_error(error: ServerError) -> String {
    let known = FAILURES.iter().find(|(failure, ..)| *failure == error.failure());
    known
        .map_or("The server could not complete the request.", |(_, words, _)| {
            words
        })
        .into()
}
/// The key of the text that says the same as this error of a server.
pub(crate) fn failure_key(error: &str) -> &'static str {
    let known = FAILURES.iter().find(|(_, words, _)| *words == error);
    known.map_or("servers_error_failed", |(.., key)| key)
}
fn provider_name(id: &str) -> &'static str {
    match id {
        JELLYFIN_ID => "Jellyfin",
        EMBY_ID => "Emby",
        PLEX_ID => "Plex",
        _ => "Media server",
    }
}
fn provider(id: &str, device: &str, profile: i32) -> Result<Box<dyn ServerProvider>> {
    let api = HttpClient::api(NetConfig::default()).map_err(|_| "Could not initialize the server client.")?;
    let scoped = nuvio_engines::servers::profile_scoped_device_id(device, profile);
    match id {
        JELLYFIN_ID => Ok(Box::new(JellyfinProvider::new(api, scoped))),
        EMBY_ID => Ok(Box::new(EmbyProvider::new(api, scoped))),
        PLEX_ID => Ok(Box::new(PlexProvider::new(api, device.to_owned()))),
        _ => Err("This server provider is not supported in the native frontend yet.".into()),
    }
}

impl Data {
    fn read_server_store(&self, key: &str) -> Result<Option<String>> {
        self.db.get_setting(&format!("{PREFIX}{key}")).map_err(err)
    }
    fn server_records(&self) -> Result<Vec<ServerConnection>> {
        self.read_server_store(&connection_key(self.profile))?
            .map(|raw| serde_json::from_str(&raw).map_err(|_| "Saved servers could not be decoded.".into()))
            .transpose()
            .map(Option::unwrap_or_default)
    }
    fn store_index(&self) -> Result<Vec<String>> {
        self.read_server_store(STORE_INDEX)?
            .map(|s| serde_json::from_str(&s).map_err(|_| "Saved server index is invalid.".into()))
            .transpose()
            .map(Option::unwrap_or_default)
    }
    fn write_server_store(&self, key: &str, value: Option<&str>) -> Result<()> {
        let mut index = self.store_index()?;
        let location = format!("{PREFIX}{key}");
        match value {
            Some(data) => {
                self.db.set_setting(&location, data).map_err(err)?;
                if !index.iter().any(|k| k == key) {
                    index.push(key.into());
                    index.sort_unstable();
                }
            }
            None => {
                self.db.remove_setting(&location).map_err(err)?;
                index.retain(|k| k != key);
            }
        }
        let bytes = serde_json::to_string(&index).map_err(err)?;
        self.db
            .set_setting(&format!("{PREFIX}{STORE_INDEX}"), &bytes)
            .map_err(err)
    }
    pub(super) fn persist_server_list(&self, rows: &[ServerConnection]) -> Result<()> {
        let data = serde_json::to_string(rows).map_err(err)?;
        self.write_server_store(&connection_key(self.profile), Some(&data))
    }
    fn scrub_if_unused(&self, reference: &str) {
        if !valid_id(reference) {
            return;
        }
        let Ok(keys) = self.store_index() else { return };
        if keys
            .iter()
            .filter(|k| k.starts_with("profile.") && k.ends_with(".connections"))
            .any(|key| match self.read_server_store(key) {
                Ok(Some(raw)) => serde_json::from_str::<Vec<ServerConnection>>(&raw)
                    .map_or(true, |rows| rows.iter().any(|r| r.credential_ref == reference)),
                Err(_) => true,
                Ok(None) => false,
            })
        {
            return;
        }
        let _ = self.write_server_store(&credential_key(reference), None);
    }
    fn server_session(&self, id: &str) -> Result<(Box<dyn ServerProvider>, ServerSession)> {
        if !self.db.provider_credentials_available() {
            return Err("Unlock the operating system credential store to use media servers.".into());
        }
        let connection = self
            .server_records()?
            .into_iter()
            .find(|r| r.id == id && r.enabled)
            .ok_or("That server is not enabled for this profile.")?;
        if !valid_id(&connection.id) || !valid_id(&connection.credential_ref) {
            return Err("Saved server identity is invalid.".into());
        }
        address(&connection.address)?;
        let token = self
            .read_server_store(&credential_key(&connection.credential_ref))?
            .filter(|t| !t.is_empty())
            .ok_or("Sign in to this server again.")?;
        let device = installation_id(&self.db).map_err(err)?;
        let api = provider(&connection.provider_id, &device, self.profile)?;
        Ok((api, ServerSession { connection, token }))
    }
    pub fn media_servers(&self) -> Result<Vec<ConnectionView>> {
        let mut output = Vec::new();
        for r in self.server_records()? {
            if !matches!(r.provider_id.as_str(), JELLYFIN_ID | EMBY_ID | PLEX_ID)
                || !valid_id(&r.id)
                || !valid_id(&r.credential_ref)
            {
                continue;
            }
            let token = self
                .read_server_store(&credential_key(&r.credential_ref))?
                .unwrap_or_default();
            let origin = address(&r.address)
                .ok()
                .and_then(|u| url::Url::parse(&u).ok())
                .map(|u| u.origin().ascii_serialization())
                .unwrap_or_default();
            output.push(ConnectionView {
                id: r.id,
                name: text(&r.name, &token),
                provider: provider_name(&r.provider_id),
                address: origin,
                libraries: r
                    .libraries
                    .into_iter()
                    .map(|mut l| {
                        l.name = text(&l.name, &token);
                        l
                    })
                    .collect(),
                enabled: r.enabled,
                signed_in: !token.is_empty(),
            });
        }
        Ok(output)
    }
    pub async fn connect_media_server(
        &self,
        id: &str,
        raw: &str,
        username: &str,
        password: &str,
    ) -> Result<Vec<ConnectionView>> {
        if !matches!(id, JELLYFIN_ID | EMBY_ID) {
            return Err(
                "Connect this provider through the existing desktop client, then reopen this profile.".into(),
            );
        }
        if !self.db.provider_credentials_available() {
            return Err("Unlock the operating system credential store before signing in.".into());
        }
        let base = address(raw)?;
        if username.trim().is_empty() {
            return Err("Enter the server username.".into());
        }
        let user_password = |s: &str| s.len() <= 4096 && !s.chars().any(|c| matches!(c, '\n' | '\r' | '\0'));
        if !user_password(username) || !user_password(password) {
            return Err("Invalid username or password.".into());
        }
        let device = installation_id(&self.db).map_err(err)?;
        let provider = provider(id, &device, self.profile)?;
        let signed = provider
            .sign_in(&base, username, password)
            .await
            .map_err(safe_error)?;
        if !is_same_server_origin(&base, &signed.address) || address(&signed.address).is_err() {
            return Err("Enter the server's final direct address before signing in.".into());
        }
        let mut record = ServerConnection {
            id: format!("c{}", uuid::Uuid::new_v4().simple()),
            provider_id: id.into(),
            name: text(&signed.server_name, &signed.token),
            address: signed.address,
            remote_server_id: signed.server_id,
            remote_user_id: signed.user_id,
            user_name: signed.user_name,
            credential_ref: format!("k{}", uuid::Uuid::new_v4().simple()),
            enabled: true,
            libraries: vec![],
            use_catalog_metadata: false,
            import_watch_state: false,
        };
        record.libraries = provider
            .libraries(&ServerSession {
                connection: record.clone(),
                token: signed.token.clone(),
            })
            .await
            .map_err(safe_error)?;
        let _guard = self.engines.servers.writes.lock().await;
        let mut rows = self.server_records()?;
        let previous = rows
            .iter()
            .position(|old| {
                old.provider_id == record.provider_id
                    && old.address == record.address
                    && old.remote_server_id == record.remote_server_id
                    && old.remote_user_id == record.remote_user_id
            })
            .map(|index| rows.remove(index));
        if let Some(old) = &previous {
            record.id = old.id.clone();
            record.use_catalog_metadata = old.use_catalog_metadata;
            record.import_watch_state = old.import_watch_state;
            for library in &mut record.libraries {
                if let Some(previous) = old.libraries.iter().find(|l| l.id == library.id) {
                    library.selected = previous.selected;
                }
            }
        }
        let key = credential_key(&record.credential_ref);
        if let Err(failure) = self.write_server_store(&key, Some(&signed.token)) {
            let _ = self.db.remove_setting(&format!("{PREFIX}{key}"));
            return Err(failure);
        }
        rows.push(record);
        if let Err(failure) = self.persist_server_list(&rows) {
            let _ = self.write_server_store(&key, None);
            return Err(failure);
        }
        if let Some(old) = previous {
            self.scrub_if_unused(&old.credential_ref);
        }
        self.engines.servers.clear();
        self.media_servers()
    }

    pub async fn set_media_server_library(
        &self,
        id: &str,
        library: &str,
        selected: bool,
    ) -> Result<Vec<ConnectionView>> {
        let _guard = self.engines.servers.writes.lock().await;
        let mut rows = self.server_records()?;
        let target = rows
            .iter_mut()
            .find(|r| r.id == id)
            .and_then(|r| r.libraries.iter_mut().find(|l| l.id == library))
            .ok_or("That library is no longer available for this profile.")?;
        target.selected = selected;
        self.persist_server_list(&rows)?;
        self.engines.servers.clear();
        self.media_servers()
    }

    pub async fn remove_media_server(&self, id: &str) -> Result<Vec<ConnectionView>> {
        let _guard = self.engines.servers.writes.lock().await;
        let mut rows = self.server_records()?;
        if let Some(index) = rows.iter().position(|r| r.id == id) {
            let removed = rows.remove(index);
            self.persist_server_list(&rows)?;
            self.scrub_if_unused(&removed.credential_ref);
            self.engines.servers.clear();
        }
        self.media_servers()
    }

    pub async fn search_media_servers(&self, query: &str) -> Result<(Vec<SearchSection>, usize)> {
        use futures::{StreamExt, stream};
        let query = query.trim();
        if query.encode_utf16().count() < 2 {
            return Ok((Vec::new(), 0));
        }
        let targets = self
            .server_records()?
            .into_iter()
            .filter(|server| server.enabled)
            .flat_map(|server| {
                [ServerMediaKind::Movie, ServerMediaKind::Series]
                    .into_iter()
                    .filter(|kind| !server.selected_libraries_for(*kind).is_empty())
                    .map(|kind| (server.id.clone(), kind))
                    .collect::<Vec<_>>()
            });
        let mut results = stream::iter(targets.map(|(id, kind)| async move {
            let (api, session) = self.server_session(&id)?;
            let libraries = session.connection.selected_libraries_for(kind);
            if libraries.is_empty() || !api.supports(ServerCapability::Search) {
                return Ok(None);
            }
            let titles = api
                .search(&session, kind, &libraries, query, 30)
                .await
                .map_err(safe_error)?;
            let manifests = self.manifests_for(&session)?;
            let mut ids = std::collections::HashSet::new();
            let items = titles
                .into_iter()
                .take(30)
                .filter_map(|title| {
                    let row = &title.preview;
                    if row.kind != kind.content_type()
                        || row.id.contains(&session.token)
                        || !ids.insert(row.id.clone())
                    {
                        return None;
                    }
                    home::preview(title, &session, &manifests)
                })
                .collect::<Vec<_>>();
            self.list_server_titles(&items);
            let section: Result<_> = Ok((!items.is_empty()).then(|| SearchSection {
                connection: id,
                name: text(&session.connection.name, &session.token),
                kind,
                items,
            }));
            section
        }))
        .buffered(4);
        let mut sections = Vec::new();
        let mut failures = 0;
        while let Some(section) = results.next().await {
            match section {
                Ok(Some(section)) => sections.push(section),
                Ok(None) => {}
                Err(_) => failures += 1,
            }
        }
        Ok((sections, failures))
    }

    pub async fn server_shelf(&self, id: &str, library: &str, offset: usize) -> Result<Shelf> {
        let (api, session) = self.server_session(id)?;
        let selected = session
            .connection
            .libraries
            .iter()
            .find(|l| l.id == library && l.selected)
            .ok_or("That server library is not selected.")?;
        let page = api
            .library_page(&session, selected, offset, 48)
            .await
            .map_err(safe_error)?;
        let loaded = page.items.len();
        let titles = page
            .items
            .into_iter()
            .map(|i| i.preview)
            .filter_map(|mut row| {
                if ServerItemRef::parse(Some(&row.id)).is_none_or(|r| r.connection_id != id) {
                    return None;
                }
                row.name = text(&row.name, &session.token);
                // Credentials and private server resource URLs aren't handed to the shared art loader.
                row.poster = None;
                row.banner = None;
                row.landscape_poster = None;
                row.logo = None;
                Some(row)
            })
            .collect();
        let next = offset.saturating_add(loaded);
        Ok(Shelf {
            titles,
            connection: id.into(),
            library: library.into(),
            next: (loaded > 0
                && page
                    .total_count
                    .map_or(loaded >= 48, |total| next < (total.max(0) as usize)))
            .then_some(next),
        })
    }

    pub async fn media_server_details(&self, id: &str, item: &str) -> Result<MetaDetails> {
        let (api, session) = self.server_session(id)?;
        let mut result = api.details(&session, item).await.map_err(safe_error)?;
        let meta = &mut result.meta;
        if ServerItemRef::parse(Some(&meta.id)).is_none_or(|r| r.connection_id != id || r.item_id != item) {
            return Err("The server returned a different item than requested.".into());
        }
        meta.name = text(&meta.name, &session.token);
        meta.description = meta.description.take().map(|s| text(&s, &session.token));
        meta.poster = home::picture(meta.poster.take(), &session);
        meta.background = home::picture(meta.background.take(), &session);
        meta.logo = home::picture(meta.logo.take(), &session);
        meta.website = None;
        meta.links.clear();
        meta.trailers.clear();
        meta.more_like_this.clear();
        meta.collection_items.clear();
        meta.season_posters.clear();
        meta.cast.clear();
        meta.videos
            .retain(|v| ServerItemRef::parse(Some(&v.id)).is_some_and(|r| r.connection_id == id));
        for v in &mut meta.videos {
            v.title = text(&v.title, &session.token);
            v.overview = v.overview.take().map(|s| text(&s, &session.token));
            v.thumbnail = home::picture(v.thumbnail.take(), &session);
            v.season_poster = None;
            v.streams.clear();
        }
        if meta.imdb_id.is_none() {
            meta.imdb_id = result.external_ids.imdb;
        }
        self.engines.servers.register(meta);
        Ok(result.meta)
    }

    pub async fn media_server_streams(&self, meta: &MetaDetails, video: &str) -> Result<Vec<StreamItem>> {
        let access = &self.engines.servers;
        if !access.visited(&meta.id, video) {
            return Err("Open the item from its media server library first.".into());
        }
        let item = ServerItemRef::parse(Some(video)).ok_or("Invalid media server item.")?;
        let parent = ServerItemRef::parse(Some(&meta.id)).ok_or("Invalid media server title.")?;
        if parent.connection_id != item.connection_id {
            return Err("Mixed server selections are not permitted.".into());
        }
        let (api, session) = self.server_session(&item.connection_id)?;
        let candidates = api
            .candidates(&session, &item.item_id)
            .await
            .map_err(safe_error)?;
        let mut state = access.state();
        state
            .candidates
            .retain(|c| c.media != meta.id || c.video != video);
        Ok(candidates
            .into_iter()
            .filter(|source| source.target.item == item)
            .take(CANDIDATE_LIMIT)
            .map(|source| {
                let display = StreamItem {
                    title: Some(text(&source.title, &session.token)),
                    description: source.description.as_deref().map(|d| text(d, &session.token)),
                    addon_name: provider_name(&session.connection.provider_id).into(),
                    addon_id: "builtin:media-server".into(),
                    stream_type: Some(format!("{DISPLAY_SOURCE}{}", uuid::Uuid::new_v4())),
                    ..Default::default()
                };
                while state.candidates.len() >= CANDIDATE_LIMIT {
                    state.candidates.pop_front();
                }
                state.candidates.push_back(Choice {
                    display: display.clone(),
                    media: meta.id.clone(),
                    video: video.into(),
                    media_extension: source
                        .filename
                        .as_deref()
                        .and_then(nuvio_core::downloads::extension_from_url)
                        .filter(|ext| {
                            matches!(
                                ext.as_str(),
                                "mkv"
                                    | "webm"
                                    | "mp4"
                                    | "mpeg"
                                    | "mpg"
                                    | "avi"
                                    | "mov"
                                    | "m4v"
                                    | "ts"
                                    | "m2ts"
                            )
                        }),
                    target: source.target,
                });
                display
            })
            .collect())
    }

    pub async fn prepare_server_download(
        &self,
        row: &StreamItem,
        media: &str,
        video: &str,
    ) -> Result<OriginalDownload> {
        if row.behavior_hints.clear_keys.is_some() {
            return Err("Protected streams cannot be downloaded.".into());
        }
        let access = &self.engines.servers;
        let revoked = access.download_revocation.subscribe();
        let (target, extension) = access
            .state()
            .candidates
            .iter()
            .find(|c| &c.display == row && c.media == media && c.video == video)
            .map(|c| (c.target.clone(), c.media_extension.clone()))
            .ok_or("Choose a current source from this media server first.")?;
        let (api, session) = self.server_session(&target.item.connection_id)?;
        let download = api.download(&session, target.clone()).await.map_err(safe_error)?;
        let lease = Arc::new(
            relay::open_original_download(&session.connection.address, target.item.connection_id, &download)
                .await
                .map_err(|_| "The server's original file could not be opened safely.")?,
        );
        let mut state = access.state();
        if revoked.has_changed().unwrap_or(true) {
            return Err("The media server changed. Choose a new stream.".into());
        }
        state.download_leases.retain(|entry| entry.strong_count() > 0);
        state.download_leases.push(Arc::downgrade(&lease));
        Ok(OriginalDownload {
            lease,
            revoked,
            extension,
        })
    }

    pub async fn prepare_media_server(
        &self,
        row: &StreamItem,
        media: &str,
        video: &str,
    ) -> Result<relay::Lease> {
        let entry = self
            .engines
            .servers
            .state()
            .candidates
            .iter()
            .find(|c| &c.display == row && c.media == media && c.video == video)
            .map(|c| c.target.clone())
            .ok_or("Choose a current source from this media server first.")?;
        let (api, session) = self.server_session(&entry.item.connection_id)?;
        let request = ServerPlaybackRequest {
            target: entry.clone(),
            capabilities: ServerPlayerCapabilities {
                direct_play_all: true,
                allow_direct_play: true,
            },
            audio_stream_index: None,
            subtitle_stream_index: None,
        };
        let media = api
            .prepare_playback(&session, request)
            .await
            .map_err(safe_error)?;
        if media.target.item != entry.item {
            return Err("The server returned a different playback item.".into());
        }
        if entry
            .media_source_id
            .as_ref()
            .is_some_and(|id| id != &media.media_source_id)
        {
            return Err("The selected media server source changed. Reload the title's streams.".into());
        }
        relay::open(&session.connection.address, &media)
            .await
            .map_err(err)
    }
}

/// Ephemeral capability and scoped revocation signal; no signed route or headers persist.
#[derive(Clone)]
pub struct OriginalDownload {
    pub lease: Arc<relay::Lease>,
    pub revoked: tokio::sync::watch::Receiver<()>,
    pub extension: Option<String>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        time::Duration,
    };

    const TOKEN: &str = "generated-server-fixture";
    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    pub(crate) fn seed_saved_player_fixture(data: &Data, provider: &str, base: &str, token: &str) {
        let local = url::Url::parse(base).unwrap();
        assert!(
            local
                .host_str()
                .and_then(|host| host.parse::<std::net::IpAddr>().ok())
                .is_some_and(|ip| ip.is_loopback())
        );
        assert!(matches!(provider, PLEX_ID | EMBY_ID));
        let mut rows = data.server_records().unwrap();
        let credential_ref = format!("fixture-{provider}-key");
        rows.push(ServerConnection {
            id: format!("fixture-{provider}"),
            provider_id: provider.into(),
            name: format!("Saved {provider} fixture"),
            address: base.into(),
            remote_server_id: format!("fixture-{provider}-remote"),
            remote_user_id: "fixture-user".into(),
            user_name: "Synthetic account".into(),
            credential_ref: credential_ref.clone(),
            enabled: true,
            use_catalog_metadata: false,
            import_watch_state: false,
            libraries: vec![ServerLibrary {
                id: "1".into(),
                name: "Fixture Movies".into(),
                kind: ServerMediaKind::Movie,
                selected: true,
            }],
        });
        data.write_server_store(&credential_key(&credential_ref), Some(token))
            .unwrap();
        data.persist_server_list(&rows).unwrap();
    }

    pub(crate) struct Fixture {
        pub(crate) base: String,
        end: Arc<AtomicBool>,
        media_hits: Arc<AtomicUsize>,
        download_hits: Arc<AtomicUsize>,
        pub(crate) search_hits: Arc<AtomicUsize>,
        worker: Option<std::thread::JoinHandle<()>>,
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            self.end.store(true, Ordering::Relaxed);
            if let Some(worker) = self.worker.take() {
                worker.join().unwrap()
            }
        }
    }
    impl Fixture {
        pub(crate) fn serve(media: Vec<u8>) -> Self {
            let socket = TcpListener::bind("127.0.0.1:0").unwrap();
            socket.set_nonblocking(true).unwrap();
            let base = format!("http://{}", socket.local_addr().unwrap());
            let end = Arc::new(AtomicBool::new(false));
            let finished = end.clone();
            let media_hits = Arc::new(AtomicUsize::new(0));
            let hit = media_hits.clone();
            let download_hits = Arc::new(AtomicUsize::new(0));
            let downloaded = download_hits.clone();
            let search_hits = Arc::new(AtomicUsize::new(0));
            let searched = search_hits.clone();
            let worker = std::thread::spawn(move || {
                let item = json!({"Id":"fixture-movie","Name":"Native server fixture","Type":"Movie","ProductionYear":2026,"Overview":"Local synthetic media",
                    "MediaSources":[{"Id":"fixture-source","Name":"Generated media","Path":"/synthetic/fixture.mp4","Container":"mp4","SupportsDirectPlay":true,"SupportsDirectStream":true,"MediaStreams":[]}]});
                while !finished.load(Ordering::Relaxed) {
                    let Ok((mut stream, _)) = socket.accept() else {
                        std::thread::sleep(Duration::from_millis(4));
                        continue;
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    let mut reader = BufReader::new(&stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or_default() == 0 {
                        continue;
                    }
                    let mut request = line.split_whitespace();
                    let verb = request.next().unwrap();
                    let head = verb == "HEAD";
                    let target =
                        url::Url::parse(&format!("http://fixture.invalid{}", request.next().unwrap()))
                            .unwrap();
                    let path = target.path();
                    let mut auth = target
                        .query_pairs()
                        .any(|(key, value)| key.eq_ignore_ascii_case("api_key") && value == TOKEN);
                    let mut range = None::<(usize, Option<usize>)>;
                    let mut length = 0usize;
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).unwrap_or_default() == 0 || header.trim().is_empty()
                        {
                            break;
                        }
                        if let Some(value) = header
                            .strip_prefix("authorization:")
                            .or_else(|| header.strip_prefix("Authorization:"))
                        {
                            auth |= value.contains(TOKEN)
                        }
                        if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap();
                        }
                        if let Some((first, last)) = header
                            .to_ascii_lowercase()
                            .strip_prefix("range: bytes=")
                            .and_then(|r| r.trim().split_once('-'))
                            && let Ok(first) = first.parse()
                        {
                            range = Some((first, last.parse().ok()));
                        }
                    }
                    let mut received = vec![0; length];
                    reader.read_exact(&mut received).unwrap();
                    if (path == "/Videos/fixture-movie/stream" || path == "/Items/fixture-source/Download")
                        && auth
                    {
                        if path == "/Items/fixture-source/Download" {
                            downloaded.fetch_add(1, Ordering::Relaxed);
                        } else {
                            hit.fetch_add(1, Ordering::Relaxed);
                        }
                        let (start, end) = range.map_or((0, media.len() - 1), |(a, b)| {
                            (a, b.unwrap_or(media.len() - 1).min(media.len() - 1))
                        });
                        if start >= media.len() || end < start {
                            let _ = write!(
                                stream,
                                "HTTP/1.1 416 Range not satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            );
                            continue;
                        }
                        let status = if range.is_some() {
                            "206 Partial Content"
                        } else {
                            "200 OK"
                        };
                        let extra = if range.is_some() {
                            format!("Content-Range: bytes {start}-{end}/{}\r\n", media.len())
                        } else {
                            String::new()
                        };
                        let payload = &media[start..=end];
                        let _ = write!(
                            stream,
                            "HTTP/1.1 {status}\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{extra}Connection: close\r\n\r\n",
                            payload.len()
                        );
                        if !head {
                            let _ = stream.write_all(payload);
                        }
                        continue;
                    }
                    let body = if path == "/System/Info/Public" {
                        Some(
                            json!({"ServerName":"Generated Jellyfin","Version":"10.10.0","ProductName":"Jellyfin","Id":"fixture-server"}),
                        )
                    } else if path == "/Users/AuthenticateByName" {
                        let input: serde_json::Value = serde_json::from_slice(&received).unwrap();
                        (input["Username"]=="fixture-user" && input["Pw"]=="local-password").then(||json!({"User":{"Id":"fixture-user-id","Name":"Local user"},"AccessToken":TOKEN,"ServerId":"fixture-server"}))
                    } else if auth {
                        match path {
                            "/UserViews" => Some(
                                json!({"Items":[{"Id":"fixture-library","Name":"Generated Movies","Type":"CollectionFolder","CollectionType":"movies"}]}),
                            ),
                            "/Items" => {
                                let terms = target
                                    .query_pairs()
                                    .find(|(k, _)| k.eq_ignore_ascii_case("searchTerm"));
                                if let Some((_, query)) = terms {
                                    assert!(
                                        target
                                            .query_pairs()
                                            .any(|(k, v)| k.eq_ignore_ascii_case("parentId")
                                                && v == "fixture-library")
                                    );
                                    searched.fetch_add(1, Ordering::Relaxed);
                                    if query == "delayed title" {
                                        std::thread::sleep(Duration::from_millis(220));
                                    }
                                    if !matches!(query.as_ref(), "private movie" | "delayed title") {
                                        Some(json!({"Items":[],"TotalRecordCount":0}))
                                    } else {
                                        let mut found = item.clone();
                                        found["Name"] = json!(format!("Native server fixture {TOKEN}"));
                                        Some(json!({"Items":[found],"TotalRecordCount":1}))
                                    }
                                } else {
                                    Some(json!({"Items":[item],"TotalRecordCount":1}))
                                }
                            }
                            "/Items/fixture-movie" => Some(item.clone()),
                            "/Items/fixture-movie/PlaybackInfo" => Some(
                                json!({"MediaSources":item["MediaSources"],"PlaySessionId":"fixture-playback"}),
                            ),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let status = if body.is_some() {
                        "200 OK"
                    } else {
                        "401 Unauthorized"
                    };
                    let body = body.unwrap_or_default().to_string();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                }
            });
            Self {
                base,
                end,
                media_hits,
                download_hits,
                search_hits,
                worker: Some(worker),
            }
        }
    }

    #[tokio::test]
    async fn private_server_search_respects_selected_profile_and_libraries() {
        let fixture = Fixture::serve(Vec::new());
        let protection = nuvio_storage::secrets::SecretProtection::required(Some(Arc::new(
            nuvio_storage::secrets::AesGcmCipher::new(&[0x4c; 32]),
        )));
        let db = Arc::new(nuvio_storage::Database::open_in_memory_with_protection(protection).unwrap());
        let data = Data::new(db.clone(), 3, 3).unwrap();
        let other_profile = Data::new(db, 4, 4).unwrap();
        let list = data
            .connect_media_server(JELLYFIN_ID, &fixture.base, "fixture-user", "local-password")
            .await
            .unwrap();
        let (sections, failed) = data.search_media_servers("private movie").await.unwrap();
        assert_eq!(failed, 0);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].kind, ServerMediaKind::Movie);
        assert_eq!(sections[0].items.len(), 1);
        let hit = &sections[0].items[0];
        assert!(!hit.name.contains(TOKEN) && hit.name.contains("[hidden]"));
        // Pictures are the server's own, and nothing says how to sign in to it.
        let pictures = [&hit.poster, &hit.banner, &hit.logo];
        assert!(pictures.into_iter().flatten().all(|url| url.starts_with(&fixture.base)));
        let told = [&hit.poster, &hit.banner, &hit.logo, &hit.description];
        assert!(told.into_iter().flatten().all(|text| !text.contains(TOKEN)));
        assert!(data.engines.servers.lists(&hit.id));
        assert_eq!(
            ServerItemRef::parse(Some(&hit.id)).unwrap().item_id,
            "fixture-movie"
        );
        assert_eq!(fixture.search_hits.load(Ordering::Relaxed), 1);
        assert!(
            other_profile
                .search_media_servers("private movie")
                .await
                .unwrap()
                .0
                .is_empty()
        );
        assert!(other_profile.search_history().unwrap().is_empty());
        assert_eq!(fixture.search_hits.load(Ordering::Relaxed), 1);
        data.set_media_server_library(&list[0].id, &list[0].libraries[0].id, false)
            .await
            .unwrap();
        assert!(
            data.search_media_servers("private movie")
                .await
                .unwrap()
                .0
                .is_empty()
        );
        assert_eq!(fixture.search_hits.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    #[ignore = "run tools/verify-desktop.sh to create a disposable generated clip and load libmpv"]
    async fn real_desktop_media_server_title_to_playback() {
        #[cfg(target_os = "linux")]
        nuvio_player::mpv_ffi::init_linux_locale();
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let fixture = Fixture::serve(std::fs::read(base.join("clip.mp4")).unwrap());
        let protection = nuvio_storage::secrets::SecretProtection::required(Some(Arc::new(
            nuvio_storage::secrets::AesGcmCipher::new(&[0x4c; 32]),
        )));
        let db = Arc::new(nuvio_storage::Database::open_in_memory_with_protection(protection).unwrap());
        let data = Data::new(db.clone(), 3, 3).unwrap();
        assert!(
            Data::new(db.clone(), 4, 4)
                .unwrap()
                .media_servers()
                .unwrap()
                .is_empty()
        );
        let list = data
            .connect_media_server(JELLYFIN_ID, &fixture.base, "fixture-user", "local-password")
            .await
            .unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].signed_in && !format!("{list:?}").contains(TOKEN));
        let credential = data.server_records().unwrap()[0].credential_ref.clone();
        let group = &list[0];
        let shelf = data
            .server_shelf(&group.id, &group.libraries[0].id, 0)
            .await
            .unwrap();
        let target = ServerItemRef::parse(Some(&shelf.titles[0].id)).unwrap();
        let meta = data
            .media_server_details(&target.connection_id, &target.item_id)
            .await
            .unwrap();
        assert_eq!(meta.name, "Native server fixture");
        let (sources, _) = data.streams(&Arc::new(meta.clone()), &meta.id).await.unwrap();
        assert!(!format!("{sources:?}").contains(TOKEN));
        let source = &sources[0];
        assert!(data.engines.can_play(source));
        assert!(
            data.prepare_playback(source, "foreign-title", &meta.id, None, None)
                .await
                .is_err()
        );
        let prepared = data
            .prepare_playback(source, &meta.id, &meta.id, None, None)
            .await
            .unwrap();
        assert!(prepared.server.is_some() && prepared.headers.is_empty() && !prepared.url.contains(TOKEN));
        let route = url::Url::parse(&prepared.url).unwrap();
        assert_eq!(route.host_str(), Some("127.0.0.1"));
        let (decoder, mut updates) = crate::player::open_config(nuvio_core::PlayerInitConfig {
            source_url: prepared.url.clone(),
            decoder_priority: nuvio_core::DecoderPriority::Software,
            ..Default::default()
        })
        .unwrap();
        let state = tokio::time::timeout(
            Duration::from_secs(9),
            updates.wait_for(|o| o.frame.is_some() && o.playback.position_ms > 0),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(state.error.is_none());
        assert!(
            fixture.media_hits.load(Ordering::Relaxed) > 0,
            "The generated video was actually read through authenticated server Range requests"
        );
        drop(state);
        drop(decoder);
        drop(prepared);
        let address = ("127.0.0.1", route.port().unwrap());
        tokio::time::timeout(Duration::from_secs(3), async {
            while tokio::net::TcpStream::connect(address).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();

        assert!(data.remove_media_server(&group.id).await.unwrap().is_empty());
        assert!(
            data.read_server_store(&credential_key(&credential))
                .unwrap()
                .is_none()
        );
        assert!(
            data.prepare_playback(source, &meta.id, &meta.id, None, None)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    #[ignore = "run tools/verify-desktop.sh to create a disposable generated clip and load libmpv"]
    async fn real_desktop_media_server_original_download_offline() {
        use crate::services::downloads::Downloads;
        use nuvio_core::downloads::{DownloadItem, DownloadStatus};
        #[cfg(target_os = "linux")]
        nuvio_player::mpv_ffi::init_linux_locale();
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = base.join("original-server-download");
        std::fs::create_dir_all(&root).unwrap();
        let generated = std::fs::read(base.join("clip.mp4")).unwrap();
        let fixture = Fixture::serve(generated.clone());
        let protection = nuvio_storage::secrets::SecretProtection::required(Some(Arc::new(
            nuvio_storage::secrets::AesGcmCipher::new(&[0x4c; 32]),
        )));
        let db = Arc::new(nuvio_storage::Database::open_in_memory_with_protection(protection).unwrap());
        let data = Data::new(db.clone(), 3, 3).unwrap();
        let other = Data::new(db.clone(), 4, 4).unwrap();
        let list = data
            .connect_media_server(JELLYFIN_ID, &fixture.base, "fixture-user", "local-password")
            .await
            .unwrap();
        let server = &list[0];
        let shelf = data
            .server_shelf(&server.id, &server.libraries[0].id, 0)
            .await
            .unwrap();
        let target = ServerItemRef::parse(Some(&shelf.titles[0].id)).unwrap();
        let meta = data
            .media_server_details(&target.connection_id, &target.item_id)
            .await
            .unwrap();
        let (sources, _) = data.streams(&Arc::new(meta.clone()), &meta.id).await.unwrap();
        let row = &sources[0];
        let downloads = Downloads::open(data.clone(), root.clone());
        let others = Downloads::open(other.clone(), root.clone());
        assert!(others.add(&meta, &meta.id, row).await.is_err());
        assert!(downloads.add(&meta, "another-reference", row).await.is_err());
        let mut protected = row.clone();
        protected.behavior_hints.clear_keys = Some("fixture".into());
        assert!(downloads.add(&meta, &meta.id, &protected).await.is_err());

        let mut news = downloads.news();
        assert_eq!(fixture.download_hits.load(Ordering::Acquire), 0);
        downloads.add(&meta, &meta.id, row).await.unwrap();
        let finished = |item: &DownloadItem| item.status == DownloadStatus::Completed;
        while !downloads.items().unwrap().iter().any(finished) {
            news.changed().await.unwrap();
        }
        let id = downloads.items().unwrap()[0].id.clone();
        assert!(fixture.download_hits.load(Ordering::Acquire) > 0);
        assert_eq!(
            fixture.media_hits.load(Ordering::Acquire),
            0,
            "Original file, not streaming endpoint"
        );
        assert!(others.items().unwrap().is_empty());
        assert!(other.downloaded_playback(&id, &root).is_err());
        let record = db
            .get_setting(&nuvio_storage::profile_setting_key("downloads", data.profile))
            .unwrap()
            .unwrap();
        assert!(!record.contains(TOKEN) && !record.contains(&fixture.base) && !record.contains("/media/"));

        let pending = data
            .prepare_server_download(row, &meta.id, &meta.id)
            .await
            .unwrap();
        let address = url::Url::parse(pending.lease.url()).unwrap();
        let socket = ("127.0.0.1", address.port().unwrap());
        assert!(tokio::net::TcpStream::connect(socket).await.is_ok());
        data.remove_media_server(&server.id).await.unwrap();
        assert!(pending.revoked.has_changed().unwrap());
        tokio::time::timeout(Duration::from_secs(3), async {
            while tokio::net::TcpStream::connect(socket).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(downloads.add(&meta, &meta.id, row).await.is_err());
        // Remove the server fixture outright; the next playback must succeed with local bytes only.
        drop(fixture);
        let (local, session) = data.downloaded_playback(&id, &root).unwrap();
        assert_eq!(std::fs::read(&local).unwrap(), generated);
        let mut config =
            crate::services::library::download_config(&local, &root, data.resume(&session).unwrap()).unwrap();
        config.decoder_priority = nuvio_core::DecoderPriority::Software;
        let (_decoder, mut output) = crate::player::open_config(config).unwrap();
        let final_state = tokio::time::timeout(
            Duration::from_secs(12),
            output.wait_for(|o| o.frame.is_some() && o.playback.position_ms > 0 && o.error.is_none()),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(final_state.error.is_none());
    }
}
