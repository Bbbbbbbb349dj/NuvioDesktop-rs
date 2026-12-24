//! Home's rows: where they come from, loading them, and what stays when the layout changes.
use super::*;
use services::home::{Definition, HomeEvent, HomeSpec, Loaded, Request};
use std::collections::HashMap;

/// `HOME_CATALOG_INITIAL_FETCH_BATCH_SIZE`.
const FIRST: usize = 4;
/// How long the featured titles wait for all of their catalogs. After that they come from the
/// ones that have answered, so that one slow source does not hold the page's first screen.
const HERO_WAIT: Duration = Duration::from_secs(8);

struct Row {
    loaded: Loaded,
    /// The same titles as the profile's layout shows them.
    shown: Arc<Rail>,
}

#[derive(Default)]
pub(in crate::desktop) struct Feed {
    /// The addons in use, with their versions.
    addons: Vec<(String, String)>,
    definitions: Vec<Definition>,
    loaded: HashMap<Arc<str>, Row>,
    pub(super) failed: HashSet<Arc<str>>,
    /// Some catalog has not answered yet.
    pub(in crate::desktop) loading: bool,
    /// The newest reading of the profile's layout, and the load that came of the last one used.
    reading: u64,
    load: u64,
    worker: Option<tokio::task::AbortHandle>,
    hero_waited: bool,
    /// The featured titles taken from collections, with what they were chosen for.
    from_collections: Option<(String, Vec<MetaPreview>)>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
    }
}

fn presented(rail: &Arc<Rail>, settings: &HomeCatalogSettings) -> Arc<Rail> {
    if !settings.hide_unreleased_content {
        return rail.clone();
    }
    let mut shown = (**rail).clone();
    services::home::release_filter(&mut shown.items, settings);
    Arc::new(shown)
}

impl Feed {
    /// The catalogs with a title to show, in the layout's order.
    fn rows(&self) -> impl Iterator<Item = (&Definition, &Arc<Rail>)> {
        self.definitions
            .iter()
            .filter_map(|d| Some((d, &self.loaded.get(&d.id)?.shown)))
            .filter(|(_, rail)| !rail.items.is_empty())
    }
    /// The rows of the page. The first four come in their order, so that none that is read moves down
    /// (`HomeRepository` waits for all four).
    fn shelves(&self) -> impl Iterator<Item = &Arc<Rail>> {
        let answered = |d: &&Definition| self.loaded.contains_key(&d.id) || self.failed.contains(&d.id);
        let mut first = self.definitions.iter().filter(|d| d.shelf).take(FIRST);
        let awaited = first.find(|d| self.loading && !answered(d)).map(|d| &d.id);
        self.rows()
            .take_while(move |(d, _)| Some(&d.id) != awaited)
            .filter(|(d, _)| d.shelf)
            .map(|(_, rail)| rail)
    }
    fn hero_settled(&self) -> bool {
        self.hero_waited
            || self
                .definitions
                .iter()
                .filter(|d| d.hero)
                .all(|d| self.loaded.contains_key(&d.id) || self.failed.contains(&d.id))
    }
}

impl Player {
    /// Brings Home up to date with the profile. The rows already loaded stay, and only catalogs
    /// that were not there before are asked for, unless `force` asks for all of them again.
    pub(in crate::desktop) fn refresh_home(&mut self, force: bool, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let writes = a.finishing.clone();
        let token = preview_epoch();
        let feed = &mut a.home.feed;
        feed.reading = token;
        if force || (!a.home.complete && feed.definitions.is_empty()) {
            feed.loading = true;
            a.home.setup_failed = false;
        }
        let read = rt().spawn(async move {
            futures::future::join_all(writes).await;
            let rows = data.continue_watching(force);
            (data.native_home_spec(), rows, data)
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |v, cx| {
                let Some(a) = v.desktop.as_mut().filter(|a| a.home.feed.reading == token) else {
                    return;
                };
                match read {
                    Ok((spec, rows, data)) => {
                        match spec {
                            Ok(spec) => v.apply_home_spec(spec, data, force, cx),
                            Err(_) => a.home.fail_setup(),
                        }
                        if let Ok(rows) = rows {
                            v.show_continue_rows(rows, cx);
                        }
                    }
                    Err(_) => a.home.fail_setup(),
                }
                v.maybe_resume_launch(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply_home_spec(&mut self, mut spec: HomeSpec, data: Data, force: bool, cx: &mut Context<Self>) {
        let a = self.app();
        if spec.collection_error {
            a.notice = Some("Could not load your saved collections.".into());
        }
        a.home_collections = Arc::new(spec.collections);
        let home = &mut a.home;
        home.setup_failed = false;
        home.has_catalog_sources = spec.has_catalog_sources;
        home.installed = spec.installed;
        home.trailers = spec.trailers;
        home.hero_details.settings = Some(spec.banner);
        home.settings = spec.settings;
        home.catalog_order = std::mem::take(&mut spec.catalog_order);
        let feed = &mut home.feed;
        feed.addons = spec.addons;
        let same = feed.definitions.len() == spec.definitions.len()
            && spec
                .definitions
                .iter()
                .all(|d| feed.definitions.iter().any(|old| old.id == d.id));
        feed.definitions = spec.definitions;
        let known: HashSet<_> = feed.definitions.iter().map(|d| d.id.clone()).collect();
        feed.loaded.retain(|id, _| known.contains(id));
        for row in feed.loaded.values_mut() {
            row.shown = presented(&row.loaded.rail, &home.settings);
        }
        if same && !force && (home.complete || feed.worker.is_some()) {
            // The same catalogs in another order, or with other settings.
            home.complete |= !feed.loading;
            self.publish_home_rows();
            self.publish_home_hero(cx);
            return;
        }
        if let Some(worker) = feed.worker.take() {
            worker.abort();
        }
        feed.failed.clear();
        feed.hero_waited = false;
        let requests: Vec<_> = feed
            .definitions
            .iter()
            .map(|definition| Request {
                definition: definition.clone(),
                loaded: feed
                    .loaded
                    .get(&definition.id)
                    .filter(|_| !force)
                    .map(|row| row.loaded.clone()),
            })
            .collect();
        feed.loading = requests.iter().any(|r| r.loaded.is_none());
        home.complete = !feed.loading;
        let token = preview_epoch();
        feed.load = token;
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let worker = rt().spawn(data.home_feed(requests, tx));
        feed.worker = Some(worker.abort_handle());
        cx.spawn(async move |this, cx| {
            while let Some(event) = rx.recv().await {
                let current = this
                    .update(cx, |v, cx| v.home_event(token, event, cx))
                    .unwrap_or(false);
                if !current {
                    return;
                }
            }
            let _ = this.update(cx, |v, cx| {
                let Some(a) = v.desktop.as_mut().filter(|a| a.home.feed.load == token) else {
                    return;
                };
                a.home.feed.worker = None;
                if a.home.feed.loading {
                    a.home.fail_setup();
                    v.publish_home_rows();
                    cx.notify();
                }
            });
        })
        .detach();
        if self.app().home.feed.loading {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(HERO_WAIT).await;
                let _ = this.update(cx, |v, cx| {
                    if let Some(a) = v.desktop.as_mut().filter(|a| a.home.feed.load == token)
                        && !a.home.feed.hero_settled()
                    {
                        a.home.feed.hero_waited = true;
                        v.publish_home_hero(cx);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.publish_home_rows();
        self.publish_home_hero(cx);
    }

    /// Returns whether the load that sent it is still the current one.
    fn home_event(&mut self, token: u64, event: HomeEvent, cx: &mut Context<Self>) -> bool {
        let Some(a) = self.desktop.as_mut().filter(|a| a.home.feed.load == token) else {
            return false;
        };
        let home = &mut a.home;
        match event {
            HomeEvent::Loaded(id, loaded) => {
                let shown = presented(&loaded.rail, &home.settings);
                home.feed.loaded.insert(id, Row { loaded, shown });
                let loading = home.feed.loading;
                self.publish_home_rows();
                // A row that grows later must not change the featured titles.
                if loading {
                    self.publish_home_hero(cx);
                }
            }
            HomeEvent::Failed(id) => {
                home.feed.loaded.remove(&id);
                home.feed.failed.insert(id);
                self.publish_home_rows();
                self.publish_home_hero(cx);
            }
            HomeEvent::Settled => {
                home.feed.loading = false;
                home.complete = true;
                self.publish_home_hero(cx);
                self.maybe_resume_launch(cx);
            }
        }
        cx.notify();
        true
    }

    fn publish_home_rows(&mut self) {
        let a = self.app();
        a.rails = a.home.feed.shelves().cloned().collect();
        update_shelves(a);
    }

    fn publish_home_hero(&mut self, cx: &mut Context<Self>) {
        let home = &mut self.app().home;
        if !home.settings.hero_enabled {
            self.set_home_slides(Vec::new(), cx);
            return;
        }
        if !home.feed.hero_settled() {
            return;
        }
        home.hero_rails = home
            .feed
            .rows()
            .filter(|(d, _)| d.hero)
            .map(|(_, rail)| rail.clone())
            .collect();
        let items = slides(&home.hero_rails, &home.settings);
        if !items.is_empty() || home.feed.loading {
            self.set_home_slides(items, cx);
            return;
        }
        self.hero_from_collections(cx);
    }

    /// A Home whose catalogs offer no featured title takes them from the shown collections.
    fn hero_from_collections(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let home = &mut a.home;
        let filled = a.home_collections.iter().filter(|c| !c.folders.is_empty());
        let mut collections: Vec<_> = filled.collect();
        let place = |c: &&nuvio_core::collections::Collection| {
            let key = format!("collection_{}", c.id);
            home.catalog_order
                .iter()
                .position(|k| *k == key)
                .unwrap_or(usize::MAX)
        };
        collections.sort_by_cached_key(place);
        // An account can have thousands of sources, so what is known goes by the few that count.
        let sources = services::home::hero_sources(collections.into_iter());
        if sources.is_empty() {
            home.feed.from_collections = None;
            self.set_home_slides(Vec::new(), cx);
            return;
        }
        let key = format!(
            "{}|{}",
            home.settings.hide_unreleased_content,
            serde_json::to_string(&sources).unwrap_or_default()
        );
        if let Some((known, items)) = &home.feed.from_collections
            && *known == key
        {
            let items = items.clone();
            self.set_home_slides(items, cx);
            return;
        }
        home.feed.from_collections = Some((key.clone(), Vec::new()));
        self.set_home_slides(Vec::new(), cx);
        let settings = self.app().home.settings.clone();
        let work = rt().spawn(data.collection_hero(sources, settings));
        cx.spawn(async move |this, cx| {
            let items = work.await.unwrap_or_default();
            let _ = this.update(cx, |v, cx| {
                if let Some((known, saved)) = v
                    .desktop
                    .as_mut()
                    .and_then(|a| a.home.feed.from_collections.as_mut())
                    && *known == key
                {
                    *saved = items;
                    v.publish_home_hero(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
