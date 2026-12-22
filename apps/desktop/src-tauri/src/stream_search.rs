//! `StreamSearchSessions` (`features/streams/StreamSearchSessions.kt`): source searches that live
//! apart from the screens showing them, so the Streams screen, the player's Sources and Episodes
//! panels, the next-episode auto-play (and its preload) and the source fallback share one search
//! per title, episode and source setup. A search in progress is joined, and a finished one with
//! results is reused for 15 minutes. Results are memory-only because addon links may expire.
//!
//! The store keeps at most 12 searches. A search for another profile, or for the same episode with
//! another source setup, is dropped on the next request (`removeObsoleteLocked`); a forced refresh
//! replaces the held one. Leaving a screen only stops listening: the search itself carries on,
//! like upstream's `scope.launch` that outlives the collector.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::BoxFuture;
use nuvio_core::stream_auto_play::{StreamGroupOrder, order_addon_streams};
use nuvio_core::streams::StreamItem;
use nuvio_engines::servers::models::{ServerError, ServerFailure};
use tokio::sync::watch;

use crate::api::ApiState;

/// Log target of the stream search timings (TST-18): one line per step, never a URL.
pub(crate) const LOG: &str = "nuvio::streams";

/// `COMPLETED_TTL_MS`.
pub(crate) const COMPLETED_TTL: Duration = Duration::from_secs(15 * 60);
/// `MAX_SESSIONS`.
pub(crate) const MAX_SESSIONS: usize = 12;

/// `StreamSearchKey`: the same title, episode and source setup for the same profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StreamSearchKey {
    pub profile_id: i32,
    pub kind: String,
    pub video_id: String,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub source_configuration: String,
}

impl StreamSearchKey {
    fn same_episode(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.video_id == other.video_id
            && self.season == other.season
            && self.episode == other.episode
    }
}

/// Why a source gave no streams. Each screen words it its own way (the Streams screen maps
/// server failures with `serverFailureText`, the player with its message keys).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SourceFailure {
    Message(String),
    Server(ServerFailure),
}

/// `StreamLoadCompletion`: one addon or server answered, or one plugin scraper finished.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StreamLoadCompletion {
    Addon {
        addon_id: String,
        streams: Vec<StreamItem>,
        error: Option<SourceFailure>,
        /// `AddonStreamGroup.isLoading`: built-in Usenet replaces its group as each indexer answers
        /// and stays loading until every one did; addons and servers answer once.
        loading: bool,
    },
    PluginScraper {
        addon_id: String,
        streams: Vec<StreamItem>,
        error: Option<String>,
    },
}

impl StreamLoadCompletion {
    fn has_streams(&self) -> bool {
        match self {
            Self::Addon { streams, .. } | Self::PluginScraper { streams, .. } => !streams.is_empty(),
        }
    }
}

#[derive(Clone, Default)]
struct Progress {
    completions: Vec<Arc<StreamLoadCompletion>>,
    /// When each completion was reported, for the timing log.
    reported_at: Vec<Instant>,
    complete: bool,
}

struct Session {
    progress: watch::Sender<Progress>,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    completed_at: Mutex<Option<Instant>>,
    invalidated: AtomicBool,
}

impl Session {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            progress: watch::channel(Progress::default()).0,
            task: Mutex::new(None),
            completed_at: Mutex::new(None),
            invalidated: AtomicBool::new(false),
        })
    }

    /// `Session.cancel`: listeners end, the search stops.
    fn cancel(&self) {
        self.invalidated.store(true, Ordering::SeqCst);
        self.progress.send_modify(|progress| progress.complete = true);
        if let Some(task) = self.task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            task.abort();
        }
    }

    fn completed_at(&self) -> Option<Instant> {
        *self.completed_at.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Hands the search tasks a way to publish each result as it arrives.
#[derive(Clone)]
pub(crate) struct Reporter(Arc<Session>);

impl Reporter {
    pub(crate) fn report(&self, completion: StreamLoadCompletion) {
        if self.0.invalidated.load(Ordering::SeqCst) {
            return;
        }
        let completion = Arc::new(completion);
        self.0.progress.send_modify(|progress| {
            progress.completions.push(completion);
            progress.reported_at.push(Instant::now());
        });
    }
}

/// What `search` returns: every result already in, then each new one, until the search ends.
pub(crate) struct StreamSearchSubscription {
    receiver: watch::Receiver<Progress>,
    emitted: usize,
    /// The results that were in when this listener joined.
    held: usize,
}

impl StreamSearchSubscription {
    fn new(receiver: watch::Receiver<Progress>) -> Self {
        let held = receiver.borrow().completions.len();
        Self {
            receiver,
            emitted: 0,
            held,
        }
    }

    pub(crate) async fn next(&mut self) -> Option<Arc<StreamLoadCompletion>> {
        self.next_with_wait().await.map(|(completion, _)| completion)
    }

    /// [`Self::next`] and how long the result waited for it since it was reported; `None` for
    /// a result that was already in when this listener joined.
    pub(crate) async fn next_with_wait(&mut self) -> Option<(Arc<StreamLoadCompletion>, Option<Duration>)> {
        loop {
            {
                let progress = self.receiver.borrow_and_update();
                if let Some(next) = take_next(&progress, &mut self.emitted, self.held) {
                    return Some(next);
                }
                if progress.complete {
                    return None;
                }
            }
            if self.receiver.changed().await.is_err() {
                let progress = self.receiver.borrow();
                return take_next(&progress, &mut self.emitted, self.held);
            }
        }
    }
}

/// The result after the `emitted` ones, and how long it waited since it was reported (`None`
/// for the `held` ones, in before the listener joined).
fn take_next(
    progress: &Progress,
    emitted: &mut usize,
    held: usize,
) -> Option<(Arc<StreamLoadCompletion>, Option<Duration>)> {
    let completion = Arc::clone(progress.completions.get(*emitted)?);
    let waited = (*emitted >= held)
        .then(|| progress.reported_at.get(*emitted).map(Instant::elapsed))
        .flatten();
    *emitted += 1;
    Some((completion, waited))
}

type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

/// `StreamSearchSessions`.
pub(crate) struct StreamSearchSessions {
    /// In insertion order, like the upstream `LinkedHashMap`.
    sessions: Mutex<Vec<(StreamSearchKey, Arc<Session>)>>,
    clock: Clock,
}

impl StreamSearchSessions {
    pub(crate) fn new() -> Arc<Self> {
        Self::with_clock(Box::new(Instant::now))
    }

    pub(crate) fn with_clock(clock: Clock) -> Arc<Self> {
        Arc::new(Self {
            sessions: Mutex::new(Vec::new()),
            clock,
        })
    }

    /// `search`: joins the held search for `key`, or starts one with `launch` when none is held
    /// or `force_refresh` is set.
    pub(crate) fn search<F>(
        self: &Arc<Self>,
        key: StreamSearchKey,
        force_refresh: bool,
        launch: F,
    ) -> StreamSearchSubscription
    where
        F: FnOnce(Reporter) -> BoxFuture<'static, ()>,
    {
        let (session, created) = {
            let mut sessions = self.lock();
            let expired = self.remove_expired_locked(&mut sessions);
            let obsolete = remove_obsolete_locked(&mut sessions, &key);
            let position = sessions.iter().position(|(existing, _)| *existing == key);
            match position {
                Some(index) if force_refresh => {
                    let (_, session) = sessions.remove(index);
                    session.cancel();
                    log::info!(
                        target: LOG,
                        "search session miss for {} {}: refresh asked",
                        key.kind,
                        key.video_id
                    );
                    self.insert_locked(&mut sessions, key.clone())
                }
                Some(index) => {
                    let held = &sessions[index].1;
                    // TST-28: a cache hit, told apart from a new search in the testers' logs.
                    log::info!(
                        target: LOG,
                        "search session reused for {} {} ({} results in, {})",
                        key.kind,
                        key.video_id,
                        held.progress.borrow().completions.len(),
                        match held.completed_at() {
                            Some(at) => format!(
                                "finished {} s ago",
                                (self.clock)().saturating_duration_since(at).as_secs()
                            ),
                            None => "still running".to_owned(),
                        }
                    );
                    (Arc::clone(held), false)
                }
                None => {
                    log::info!(
                        target: LOG,
                        "search session miss for {} {}: {}{}",
                        key.kind,
                        key.video_id,
                        miss_reason(&key, &expired, &obsolete),
                        if force_refresh { " (refresh asked)" } else { "" }
                    );
                    self.insert_locked(&mut sessions, key.clone())
                }
            }
        };
        let subscription = StreamSearchSubscription::new(session.progress.subscribe());
        if created {
            let store = Arc::clone(self);
            let running = Arc::clone(&session);
            let work = launch(Reporter(Arc::clone(&session)));
            let started = Instant::now();
            let handle = tauri::async_runtime::spawn(async move {
                work.await;
                log::info!(
                    target: LOG,
                    "source search for {} {} finished after {} ms",
                    key.kind,
                    key.video_id,
                    started.elapsed().as_millis()
                );
                store.complete(&key, &running);
            });
            let mut task = session.task.lock().unwrap_or_else(|e| e.into_inner());
            if session.invalidated.load(Ordering::SeqCst) {
                handle.abort();
            } else {
                *task = Some(handle);
            }
        }
        subscription
    }

    /// `clear`: drops every held search.
    pub(crate) fn clear(&self) {
        let removed: Vec<_> = self.lock().drain(..).collect();
        for (_, session) in removed {
            session.cancel();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(StreamSearchKey, Arc<Session>)>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn insert_locked(
        &self,
        sessions: &mut Vec<(StreamSearchKey, Arc<Session>)>,
        key: StreamSearchKey,
    ) -> (Arc<Session>, bool) {
        let session = Session::new();
        sessions.push((key, Arc::clone(&session)));
        // `trimLocked`: the oldest searches go first.
        while sessions.len() > MAX_SESSIONS {
            let (_, oldest) = sessions.remove(0);
            oldest.cancel();
        }
        (session, true)
    }

    /// `complete`: a finished search with results is kept for the TTL, one without is dropped.
    fn complete(&self, key: &StreamSearchKey, session: &Arc<Session>) {
        session.progress.send_modify(|progress| progress.complete = true);
        if session.invalidated.load(Ordering::SeqCst) {
            return;
        }
        let mut sessions = self.lock();
        let Some(index) = sessions
            .iter()
            .position(|(existing, held)| existing == key && Arc::ptr_eq(held, session))
        else {
            return;
        };
        let has_results = session
            .progress
            .borrow()
            .completions
            .iter()
            .any(|completion| completion.has_streams());
        if has_results {
            *session.completed_at.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.clock)());
        } else {
            sessions.remove(index);
        }
    }

    /// Drops the searches finished more than the TTL ago and returns their keys.
    fn remove_expired_locked(
        &self,
        sessions: &mut Vec<(StreamSearchKey, Arc<Session>)>,
    ) -> Vec<StreamSearchKey> {
        let now = (self.clock)();
        let mut removed = Vec::new();
        sessions.retain(|(key, session)| {
            let expired = session
                .completed_at()
                .is_some_and(|completed_at| now.saturating_duration_since(completed_at) >= COMPLETED_TTL);
            if expired {
                session.cancel();
                removed.push(key.clone());
            }
            !expired
        });
        removed
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.lock().len()
    }
}

/// `removeObsoleteLocked`: another profile's searches, and searches for the same episode with an
/// older source setup, are dropped. Returns the dropped keys.
fn remove_obsolete_locked(
    sessions: &mut Vec<(StreamSearchKey, Arc<Session>)>,
    requested: &StreamSearchKey,
) -> Vec<StreamSearchKey> {
    let mut removed = Vec::new();
    sessions.retain(|(existing, session)| {
        let other_profile = existing.profile_id != requested.profile_id;
        let older_setup = existing.same_episode(requested)
            && existing.source_configuration != requested.source_configuration;
        if other_profile || older_setup {
            session.cancel();
            removed.push(existing.clone());
        }
        !(other_profile || older_setup)
    });
    removed
}

/// Why no held search answered `key` (TST-28), without the addon URLs the setup carries: the
/// held one expired, was made with another source setup (which kinds of source changed), or
/// none was held for this title and episode.
fn miss_reason(key: &StreamSearchKey, expired: &[StreamSearchKey], obsolete: &[StreamSearchKey]) -> String {
    if expired.iter().any(|held| held == key) {
        return format!("the held search expired ({} min)", COMPLETED_TTL.as_secs() / 60);
    }
    if let Some(older) = obsolete
        .iter()
        .find(|held| held.profile_id == key.profile_id && held.same_episode(key))
    {
        return format!(
            "the held search used another source setup ({} changed)",
            changed_source_kinds(&older.source_configuration, &key.source_configuration).join(", ")
        );
    }
    "no search held for it".to_owned()
}

/// The kinds of source (`addon`, `server`, `usenet`, `plugin`, `debrid`) whose entries differ
/// between two `sourceConfiguration`s.
fn changed_source_kinds(before: &str, after: &str) -> Vec<&'static str> {
    const KINDS: [&str; 5] = ["addon", "server", "usenet", "plugin", "debrid"];
    let entries = |configuration: &str, kind: &str| -> Vec<String> {
        configuration
            .split('|')
            .filter(|part| part.split(':').next() == Some(kind))
            .map(str::to_owned)
            .collect()
    };
    KINDS
        .into_iter()
        .filter(|kind| entries(before, kind) != entries(after, kind))
        .collect()
}

fn shared() -> &'static Arc<StreamSearchSessions> {
    static SESSIONS: OnceLock<Arc<StreamSearchSessions>> = OnceLock::new();
    SESSIONS.get_or_init(StreamSearchSessions::new)
}

/// Drops every held search: the profile changed or the account's data was wiped.
pub(crate) fn clear() {
    shared().clear();
}

/// Keeps a webview-supplied label to letters, digits and `_ - : .` (64 characters at most).
/// Redacted first: without its separators, a URL or a configuration inside an addon's id is no
/// longer recognised by the log (LOG-08).
fn clean_label(text: &str) -> String {
    crate::logging::redact_line(text)
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | ':' | '.' | ' ')
        })
        .take(64)
        .collect()
}

/// A timing the webview measured (the Streams panel from opening to its first streams on screen):
/// the webview's own console never reaches the log file. Async, so it never runs on the main
/// thread the webview paints with.
#[tauri::command]
pub async fn streams_ui_timing(scope: String, step: String, elapsed_ms: f64, count: Option<u32>) {
    log::info!(
        target: "nuvio::ui",
        "{} - {}: {:.0} ms{} [{} ms since start]",
        clean_label(&scope),
        clean_label(&step),
        elapsed_ms.max(0.0),
        count.map(|count| format!(" ({count})")).unwrap_or_default(),
        crate::logging::uptime_ms()
    );
}

// ---- Targets -----------------------------------------------------------------------------------

/// `InstalledStreamAddonTarget`: one enabled stream addon with its display name, instance id and
/// manifest (`StreamsRepository.kt:210-220` / `PlayerStreamsRepository.kt:307-318`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InstalledStreamAddonTarget {
    pub addon_name: String,
    pub addon_id: String,
    pub manifest: nuvio_core::addons::AddonManifest,
    pub manifest_url: String,
}

/// Builds the stream addon targets from the enabled `ManagedAddon`s in installation order,
/// keeping `displayTitle` as the group name and the installed order value.
fn stream_addon_targets_from(
    addons: impl IntoIterator<Item = nuvio_core::addons::ManagedAddon>,
    kind: &str,
    video_id: &str,
) -> Vec<InstalledStreamAddonTarget> {
    addons
        .into_iter()
        .filter_map(|addon| {
            let manifest = addon.manifest.clone()?;
            if !manifest.supports_resource("stream", kind, video_id) {
                return None;
            }
            let addon_name = addon.display_title();
            let addon_id = crate::api::stream_addon_instance_id(&manifest);
            Some(InstalledStreamAddonTarget {
                addon_name,
                addon_id,
                manifest,
                manifest_url: addon.manifest_url,
            })
        })
        .collect()
}

/// The enabled stream addons from the active profile repository.
pub(crate) fn installed_stream_targets(
    api: &crate::api::ApiState,
    kind: &str,
    video_id: &str,
) -> Vec<InstalledStreamAddonTarget> {
    stream_addon_targets_from(
        api.repository().active_addons().unwrap_or_default(),
        kind,
        video_id,
    )
}

/// `StreamSearchTargets`: the addons, servers and plugin scrapers one search queries.
pub(crate) struct StreamSearchTargets {
    pub kind: String,
    pub video_id: String,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub stream_addons: Vec<InstalledStreamAddonTarget>,
    pub server_sources: Vec<crate::servers_streams::ServerSource>,
    pub plugin_groups: Vec<crate::plugins::PluginRuntimeGroup>,
    /// `usenetSource`: the built-in Usenet search, when it is set up and can search this title.
    pub usenet_source: Option<crate::usenet::UsenetStreamTarget>,
    /// `LocalDebridAvailabilityService.cacheCheckConfiguration()`: the account streams are
    /// checked with, as the checked streams are kept with the search.
    pub debrid_configuration: String,
}

impl StreamSearchTargets {
    pub(crate) fn is_empty(&self) -> bool {
        self.stream_addons.is_empty()
            && self.server_sources.is_empty()
            && self.plugin_groups.is_empty()
            && self.usenet_source.is_none()
    }

    /// `sourceConfiguration`: changes whenever the queried sources or the debrid account change,
    /// so a search for an older setup is not reused.
    pub(crate) fn source_configuration(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for addon in &self.stream_addons {
            parts.push(format!("addon:{}", addon.addon_id));
        }
        for source in &self.server_sources {
            parts.push(format!("server:{}", source.addon_id));
        }
        if let Some(source) = &self.usenet_source {
            parts.push(format!("usenet:{}", source.configuration_key()));
        }
        for group in &self.plugin_groups {
            let scrapers: Vec<&str> = group.scrapers.iter().map(|scraper| scraper.id.as_str()).collect();
            parts.push(format!("plugin:{}:{}", group.addon_id, scrapers.join(",")));
        }
        parts.push(format!("debrid:{}", self.debrid_configuration));
        parts.join("|")
    }

    pub(crate) fn key(&self, profile_id: i32) -> StreamSearchKey {
        StreamSearchKey {
            profile_id,
            kind: self.kind.clone(),
            video_id: self.video_id.clone(),
            season: self.season,
            episode: self.episode,
            source_configuration: self.source_configuration(),
        }
    }

    /// `installedAddonOrder`: built-in Usenet is listed where it was placed among the addons
    /// (`BuiltInUsenetOrder.sourceOrder`).
    pub(crate) fn installed_order(&self) -> Vec<String> {
        let names: Vec<String> = self
            .stream_addons
            .iter()
            .map(|addon| addon.addon_name.clone())
            .collect();
        let urls: Vec<String> = self
            .stream_addons
            .iter()
            .map(|addon| addon.manifest_url.clone())
            .collect();
        nuvio_engines::usenet::order::source_order(
            &names,
            &urls,
            self.usenet_source
                .as_ref()
                .map(|_| nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_NAME),
            self.usenet_source
                .as_ref()
                .and_then(|source| source.config.addons_above.as_deref()),
        )
    }

    /// `preferredGroupIds`.
    pub(crate) fn preferred_group_ids(&self) -> HashSet<String> {
        self.server_sources
            .iter()
            .filter(|source| source.preferred)
            .map(|source| source.addon_id.clone())
            .collect()
    }
}

/// `LocalDebridAvailabilityService.cacheCheckConfiguration`: provider and a hash of the key of
/// the account that checks torrent caches, or `none`.
pub(crate) fn debrid_configuration(settings: &nuvio_engines::debrid::settings::DebridSettings) -> String {
    use std::hash::{Hash, Hasher};
    match nuvio_engines::debrid::availability::cache_check_account(settings) {
        Some(account) => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            account.api_key.hash(&mut hasher);
            format!("{}:{}", account.provider.id, hasher.finish())
        }
        None => "none".to_owned(),
    }
}

/// The targets of `StreamsRepository.load` / `PlayerStreamsRepository.fetchStreams`: native
/// server ids query only their server; otherwise every enabled stream addon that serves the id,
/// the server sources and the enabled plugin scrapers for the type.
pub(crate) async fn build_targets(
    app: &tauri::AppHandle,
    api: &Arc<ApiState>,
    kind: &str,
    video_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
    content_id: Option<&str>,
) -> StreamSearchTargets {
    let started = Instant::now();
    let is_native_server = nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(video_id));
    // Built-in sources are searched on play, so a title can play even with no addon installed.
    let usenet_source = if is_native_server {
        None
    } else {
        crate::usenet::stream_target(api, kind, video_id, season, episode, content_id)
    };
    let stream_addons = if is_native_server {
        Vec::new()
    } else {
        installed_stream_targets(api, kind, video_id)
    };
    let server_sources = crate::servers_streams::server_sources(api, kind, video_id, season, episode);
    let local_ms = started.elapsed().as_millis();
    let plugins_started = Instant::now();
    let plugin_groups = if is_native_server {
        Vec::new()
    } else {
        crate::plugins::runtime_plugin_groups(app, api, kind).await
    };
    log::info!(
        target: LOG,
        "targets for {kind} {video_id}: {} addons, {} servers, {} plugin groups, built-in Usenet {} \
         ({local_ms} ms, plugins {} ms)",
        stream_addons.len(),
        server_sources.len(),
        plugin_groups.len(),
        if usenet_source.is_some() { "on" } else { "off" },
        plugins_started.elapsed().as_millis(),
    );
    StreamSearchTargets {
        kind: kind.to_owned(),
        video_id: video_id.to_owned(),
        season,
        episode,
        stream_addons,
        server_sources,
        plugin_groups,
        usenet_source,
        debrid_configuration: debrid_configuration(&crate::debrid::load_settings(api)),
    }
}

/// `StreamSearchSessions.search` for the active profile.
pub(crate) fn search(
    api: &Arc<ApiState>,
    apis: Arc<nuvio_engines::debrid::provider_apis::DebridProviderApis>,
    targets: StreamSearchTargets,
    force_refresh: bool,
) -> StreamSearchSubscription {
    let key = targets.key(api.profile());
    let api = Arc::clone(api);
    shared().search(key, force_refresh, move |reporter| {
        launch_stream_search_tasks(api, apis, targets, force_refresh, reporter)
    })
}

/// `launchStreamSearchTasks`: every addon, server and plugin scraper in parallel, each result
/// reported as it arrives.
pub(crate) fn launch_stream_search_tasks(
    api: Arc<ApiState>,
    apis: Arc<nuvio_engines::debrid::provider_apis::DebridProviderApis>,
    targets: StreamSearchTargets,
    force_refresh: bool,
    reporter: Reporter,
) -> BoxFuture<'static, ()> {
    let targets = Arc::new(targets);
    let debrid_settings = Arc::new(crate::debrid::load_settings(&api));
    let mut tasks: Vec<BoxFuture<'static, ()>> = Vec::new();
    for addon in targets.stream_addons.iter().cloned() {
        let (api, apis, targets, settings, reporter) = (
            Arc::clone(&api),
            Arc::clone(&apis),
            Arc::clone(&targets),
            Arc::clone(&debrid_settings),
            reporter.clone(),
        );
        tasks.push(
            async move {
                let addon_id = addon.addon_id.clone();
                let started = Instant::now();
                let completion = match api
                    .client
                    .fetch_streams(
                        &addon.manifest,
                        &targets.kind,
                        &targets.video_id,
                        force_refresh,
                        None,
                    )
                    .await
                {
                    Ok(streams) => {
                        let streams: Vec<StreamItem> = streams
                            .into_iter()
                            .map(|mut stream| {
                                stream.addon_id = addon_id.clone();
                                stream.addon_name = addon.addon_name.clone();
                                stream
                            })
                            .collect();
                        // `withDebridAvailability`: once per search, so every screen joining it
                        // gets the checked streams.
                        let checked = Instant::now();
                        let streams = nuvio_engines::debrid::availability::with_debrid_availability(
                            streams, &settings, &apis,
                        )
                        .await;
                        let checked = checked.elapsed();
                        if checked >= Duration::from_millis(50) {
                            log::info!(
                                target: LOG,
                                "addon \"{}\": debrid cache check took {} ms",
                                addon.addon_name,
                                checked.as_millis()
                            );
                        }
                        StreamLoadCompletion::Addon {
                            addon_id,
                            streams,
                            error: None,
                            loading: false,
                        }
                    }
                    Err(nuvio_addons::AddonError::Cancelled) => StreamLoadCompletion::Addon {
                        addon_id,
                        streams: Vec::new(),
                        error: None,
                        loading: false,
                    },
                    Err(failure) => {
                        log::info!(
                            target: LOG,
                            "addon \"{}\" failed after {} ms: {}",
                            addon.addon_name,
                            started.elapsed().as_millis(),
                            crate::api::addon_failure_summary(&failure)
                        );
                        StreamLoadCompletion::Addon {
                            addon_id,
                            streams: Vec::new(),
                            error: Some(SourceFailure::Message(failure.to_string())),
                            loading: false,
                        }
                    }
                };
                reporter.report(completion);
            }
            .boxed(),
        );
    }
    for source in &targets.server_sources {
        let (api, targets, reporter) = (Arc::clone(&api), Arc::clone(&targets), reporter.clone());
        let addon_id = source.addon_id.clone();
        tasks.push(
            async move {
                let started = Instant::now();
                let result = crate::servers_streams::streams_for_addon(
                    &api,
                    &targets.kind,
                    &targets.video_id,
                    &addon_id,
                    targets.season,
                    targets.episode,
                    force_refresh,
                )
                .await;
                let (streams, error) = match result {
                    Ok(streams) => (streams, None),
                    Err(ServerError::Cancelled) => (Vec::new(), None),
                    Err(error) => (Vec::new(), Some(SourceFailure::Server(error.failure()))),
                };
                log::info!(
                    target: LOG,
                    "server source answered after {} ms: {} streams{}",
                    started.elapsed().as_millis(),
                    streams.len(),
                    if error.is_some() { " (failed)" } else { "" }
                );
                reporter.report(StreamLoadCompletion::Addon {
                    addon_id,
                    streams,
                    error,
                    loading: false,
                });
            }
            .boxed(),
        );
    }
    for group in &targets.plugin_groups {
        for scraper in &group.scrapers {
            let (api, targets, reporter) = (Arc::clone(&api), Arc::clone(&targets), reporter.clone());
            let (scraper, addon_id, addon_name) =
                (scraper.clone(), group.addon_id.clone(), group.addon_name.clone());
            tasks.push(
                async move {
                    let started = Instant::now();
                    let streams = crate::plugins::execute_scraper_streams(
                        &api,
                        &scraper,
                        &addon_name,
                        &addon_id,
                        &targets.kind,
                        &targets.video_id,
                        targets.season,
                        targets.episode,
                    )
                    .await;
                    log::info!(
                        target: LOG,
                        "plugin scraper \"{}\" answered after {} ms: {} streams",
                        scraper.name,
                        started.elapsed().as_millis(),
                        streams.len()
                    );
                    reporter.report(StreamLoadCompletion::PluginScraper {
                        addon_id,
                        streams,
                        error: None,
                    });
                }
                .boxed(),
            );
        }
    }
    if let Some(source) = targets.usenet_source.clone() {
        let (api, reporter) = (Arc::clone(&api), reporter.clone());
        // Each update replaces the group; it stays loading until every indexer answered.
        tasks.push(
            async move {
                let started = Instant::now();
                crate::usenet::search_stream_source(api, source, &mut |group| {
                    log::info!(
                        target: LOG,
                        "built-in Usenet: {} streams{} after {} ms",
                        group.streams.len(),
                        if group.is_loading { ", still searching" } else { "" },
                        started.elapsed().as_millis()
                    );
                    reporter.report(StreamLoadCompletion::Addon {
                        addon_id: group.addon_id,
                        streams: group.streams,
                        error: group.error.map(SourceFailure::Message),
                        loading: group.is_loading,
                    });
                })
                .await;
            }
            .boxed(),
        );
    }
    async move {
        futures::future::join_all(tasks).await;
    }
    .boxed()
}

// ---- One screen's view of a search -------------------------------------------------------------

/// `AddonStreamGroup` as the player panels and auto-play keep it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SearchGroup {
    pub addon_id: String,
    pub addon_name: String,
    pub streams: Vec<StreamItem>,
    pub loading: bool,
    pub error: Option<SourceFailure>,
}

impl SearchGroup {
    pub(crate) fn loading(addon_id: &str, addon_name: &str) -> Self {
        Self {
            addon_id: addon_id.to_owned(),
            addon_name: addon_name.to_owned(),
            streams: Vec::new(),
            loading: true,
            error: None,
        }
    }
}

impl StreamGroupOrder for SearchGroup {
    fn order_addon_id(&self) -> &str {
        &self.addon_id
    }

    fn order_addon_name(&self) -> &str {
        &self.addon_name
    }

    fn is_direct_debrid_group(&self) -> bool {
        self.streams
            .iter()
            .any(|stream| stream.is_addon_debrid_candidate() && stream.is_direct_debrid_stream())
    }
}

/// The publishing half of `PlayerStreamsRepository.fetchStreams`: each completion replaces its
/// group (`publishStreamGroup`) or merges into its plugin group, then the groups are ordered again
/// with `orderAddonStreams`.
pub(crate) struct SearchMerge {
    installed_order: Vec<String>,
    preferred_group_ids: HashSet<String>,
    plugin_remaining: HashMap<String, usize>,
    plugin_first_error: HashMap<String, String>,
}

impl SearchMerge {
    /// The loading placeholders: addons, plugin groups, then server sources, ordered.
    pub(crate) fn new(targets: &StreamSearchTargets) -> (Self, Vec<SearchGroup>) {
        let merge = Self {
            installed_order: targets.installed_order(),
            preferred_group_ids: targets.preferred_group_ids(),
            plugin_remaining: targets
                .plugin_groups
                .iter()
                .map(|group| (group.addon_id.clone(), group.scrapers.len()))
                .collect(),
            plugin_first_error: HashMap::new(),
        };
        let groups: Vec<SearchGroup> = targets
            .stream_addons
            .iter()
            .map(|addon| SearchGroup::loading(&addon.addon_id, &addon.addon_name))
            .chain(
                targets
                    .plugin_groups
                    .iter()
                    .map(|group| SearchGroup::loading(&group.addon_id, &group.addon_name)),
            )
            .chain(
                targets
                    .server_sources
                    .iter()
                    .map(|source| SearchGroup::loading(&source.addon_id, &source.addon_name)),
            )
            .chain(targets.usenet_source.iter().map(|_| {
                SearchGroup::loading(
                    nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_ID,
                    nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_NAME,
                )
            }))
            .collect();
        let groups = order_addon_streams(groups, &merge.installed_order, &merge.preferred_group_ids);
        (merge, groups)
    }

    /// Applies one completion, already through the screen's `presentStreamGroup` (`presented`).
    pub(crate) fn apply(&mut self, groups: &mut Vec<SearchGroup>, completion: StreamLoadCompletion) {
        match completion {
            StreamLoadCompletion::Addon {
                addon_id,
                streams,
                error,
                loading,
            } => {
                if let Some(group) = groups.iter_mut().find(|group| group.addon_id == addon_id) {
                    group.streams = streams;
                    group.loading = loading;
                    group.error = error;
                }
            }
            StreamLoadCompletion::PluginScraper {
                addon_id,
                streams,
                error,
            } => {
                let remaining = self
                    .plugin_remaining
                    .get(&addon_id)
                    .copied()
                    .unwrap_or(1)
                    .saturating_sub(1);
                self.plugin_remaining.insert(addon_id.clone(), remaining);
                if let Some(error) = error.filter(|error| !error.trim().is_empty()) {
                    self.plugin_first_error.entry(addon_id.clone()).or_insert(error);
                }
                if let Some(group) = groups.iter_mut().find(|group| group.addon_id == addon_id) {
                    if !streams.is_empty() {
                        let mut merged = std::mem::take(&mut group.streams);
                        merged.extend(streams);
                        group.streams = crate::plugins::sorted_for_grouped_display(merged);
                    }
                    group.loading = remaining > 0;
                    group.error = if group.streams.is_empty() && !group.loading {
                        self.plugin_first_error
                            .get(&addon_id)
                            .cloned()
                            .map(SourceFailure::Message)
                    } else {
                        None
                    };
                }
            }
        }
        *groups = order_addon_streams(
            std::mem::take(groups),
            &self.installed_order,
            &self.preferred_group_ids,
        );
    }
}

/// `withoutPendingGroups`: a search dropped before it finished leaves its remaining sources
/// without a result.
pub(crate) fn settle_pending(groups: &mut [SearchGroup]) {
    for group in groups.iter_mut().filter(|group| group.loading) {
        group.loading = false;
    }
}

/// `completion` with its streams through `present` (`presentStreamGroup`).
pub(crate) fn presented(
    completion: &StreamLoadCompletion,
    present: impl Fn(Vec<StreamItem>) -> Vec<StreamItem>,
) -> StreamLoadCompletion {
    match completion {
        StreamLoadCompletion::Addon {
            addon_id,
            streams,
            error,
            loading,
        } => StreamLoadCompletion::Addon {
            addon_id: addon_id.clone(),
            // Results held from earlier predate releases tried since: label and arrange them again.
            streams: present(crate::usenet::arrange_outcomes(addon_id, streams.clone())),
            error: error.clone(),
            loading: *loading,
        },
        StreamLoadCompletion::PluginScraper {
            addon_id,
            streams,
            error,
        } => StreamLoadCompletion::PluginScraper {
            addon_id: addon_id.clone(),
            streams: present(streams.clone()),
            error: error.clone(),
        },
    }
}

/// `presentStreamGroup`: the badge rules, then `DebridStreamPresentation.apply`.
pub(crate) fn present_streams(
    streams: Vec<StreamItem>,
    badges: &nuvio_core::badges::DeferredStreamBadges,
    debrid_settings: &nuvio_engines::debrid::settings::DebridSettings,
) -> Vec<StreamItem> {
    let streams: Vec<StreamItem> = streams
        .into_iter()
        .map(|stream| {
            badges.present(stream, |candidate| {
                debrid_settings.can_resolve_playable_links()
                    && nuvio_engines::debrid::presentation::is_managed_debrid_stream(candidate)
            })
        })
        .collect();
    nuvio_engines::debrid::presentation::apply(streams, debrid_settings)
}

#[cfg(test)]
#[path = "stream_search_tests.rs"]
mod tests;
