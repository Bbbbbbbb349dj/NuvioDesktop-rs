//! Home's rows: where they come from, loading them, and what stays when the layout changes.
use super::*;
use services::home::{Definition, HeroCache, HomeEvent, HomeSpec, Loaded, Request};
use std::collections::HashMap;

/// `HOME_CATALOG_INITIAL_FETCH_BATCH_SIZE`.
const FIRST: usize = 4;
/// Only the ordered shelves wait for gaps in their first batch.
const SHELF_WAIT: Duration = Duration::from_secs(8);

pub(super) struct Row {
    loaded: Loaded,
    /// The same titles as the profile's layout shows them.
    shown: Arc<Rail>,
    /// How many titles it came with. The featured ones are chosen of those, and stay when it grows.
    first: usize,
}
impl Row {
    /// The row as it came.
    fn first(&self, settings: &HomeCatalogSettings) -> Arc<Rail> {
        let whole = &self.loaded.rail;
        if self.first >= whole.items.len() {
            return self.shown.clone();
        }
        let items = whole.items[..self.first].to_vec();
        let first = Rail {
            query: whole.query.clone(),
            genre: whole.genre.clone(),
            catalog: whole.catalog.clone(),
            items,
            more: whole.more,
            skip: whole.skip,
        };
        presented(&Arc::new(first), settings)
    }
}

#[derive(Default)]
pub(in crate::desktop) struct Feed {
    /// The addons in use, with their versions.
    addons: Vec<(String, String)>,
    definitions: Vec<Definition>,
    pub(super) loaded: HashMap<Arc<str>, Row>,
    pub(super) failed: HashSet<Arc<str>>,
    /// Some catalog has not answered yet.
    pub(in crate::desktop) loading: bool,
    /// The newest reading of the profile's layout, and the load that came of the last one used.
    reading: u64,
    load: u64,
    worker: Option<tokio::task::AbortHandle>,
    cache: Option<HeroCache>,
    saving: Option<tokio::task::JoinHandle<()>>,
    saved: Option<(Vec<MetaPreview>, usize)>,
    images: Option<nuvio_net::ImageCache>,
    front: Vec<String>,
    collection_sources: Vec<nuvio_core::collections::CollectionSource>,
    /// The first rows were shown, so from now on each one comes as soon as it is there.
    opened: bool,
    /// The featured titles taken from collections, with what they were chosen for.
    from_collections: Option<(String, Option<Vec<MetaPreview>>)>,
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
    /// Those of these catalogs that have a title to show.
    fn shown<'a>(&'a self, of: &'a [Definition]) -> impl Iterator<Item = (&'a Definition, &'a Arc<Rail>)> {
        of.iter()
            .filter_map(|d| Some((d, &self.loaded.get(&d.id)?.shown)))
            .filter(|(_, rail)| !rail.items.is_empty())
    }
    /// Where the first of the first four rows is that has not answered yet.
    fn awaited(&self) -> Option<usize> {
        let shelves = self.definitions.iter().enumerate().filter(|(_, d)| d.shelf);
        let mut first = shelves.take(FIRST).filter(|_| self.loading && !self.opened);
        let known = |d: &Definition| self.loaded.contains_key(&d.id) || self.failed.contains(&d.id);
        first.find(|(_, d)| !known(d)).map(|(at, _)| at)
    }
    /// The rows of the page. The first four come in their order, so that none that is read moves down
    /// (`HomeRepository` waits for all four).
    fn shelves(&mut self) -> Vec<Arc<Rail>> {
        let awaited = self.awaited();
        self.opened |= awaited.is_none() && self.definitions.iter().any(|d| d.shelf);
        let before = &self.definitions[..awaited.unwrap_or(self.definitions.len())];
        let shelves = self.shown(before).filter(|(d, _)| d.shelf);
        shelves.map(|(_, rail)| rail.clone()).collect()
    }
    fn hero_settled(&self) -> bool {
        self.definitions
            .iter()
            .filter(|d| d.hero)
            .all(|d| self.loaded.contains_key(&d.id) || self.failed.contains(&d.id))
    }
}

impl Player {
    /// Brings Home up to date with the profile. The rows already loaded stay, and only catalogs
    /// that were not there before are asked for, unless `force` asks for all of them again.
    pub(in crate::desktop) fn refresh_home(&mut self, force: bool, cx: &mut Context<Self>) {
        self.read_continue_watching(force, cx);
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
            let spec = data.native_home_spec().ok()?;
            let cache = HeroCache::for_home(&data, &spec);
            let saved = cache.as_ref().and_then(HeroCache::read);
            Some((spec, cache, saved, data))
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |v, cx| {
                let Some(a) = v.desktop.as_mut().filter(|a| a.home.feed.reading == token) else {
                    return;
                };
                match read {
                    Ok(Some((spec, cache, saved, data))) => {
                        let home = &mut a.home;
                        if home.feed.cache != cache {
                            home.feed.cache = cache;
                            home.feed.saved = saved.clone();
                            let (slides, position) = saved.unwrap_or_default();
                            home.slides = slides;
                            home.pager.place(position);
                        }
                        v.apply_home_spec(spec, data, force, cx);
                    }
                    _ => a.home.fail_setup(),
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
        feed.images = data.images.clone();
        home.prioritize_art();
        let feed = &mut home.feed;
        feed.addons = spec.addons;
        feed.collection_sources = spec.collection_sources;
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
                cx.background_executor().timer(SHELF_WAIT).await;
                let _ = this.update(cx, |v, cx| {
                    let feed = v.desktop.as_mut().map(|a| &mut a.home.feed);
                    if let Some(feed) = feed.filter(|feed| feed.load == token)
                        && feed.awaited().is_some()
                    {
                        feed.opened = true;
                        v.publish_home_rows();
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
                let loading = home.feed.loading;
                let grows = home.feed.loaded.get(&id).filter(|_| !loading);
                let first = grows.map_or(loaded.rail.items.len(), |row| row.first);
                let hero = home.feed.definitions.iter().any(|d| d.hero && d.id == id);
                home.feed.loaded.insert(id, Row { loaded, shown, first });
                self.publish_home_rows();
                // A row that grows later must not change the featured titles.
                if loading && hero {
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
        a.rails = a.home.feed.shelves();
        let instant = a.data.as_ref().is_some_and(|d| d.performance.instant);
        let front: Vec<_> = a
            .rails
            .iter()
            .take(if instant { FIRST } else { 0 })
            .flat_map(|rail| rail.items.iter().take(10).filter_map(|m| m.poster.clone()))
            .collect();
        if a.home.feed.front != front {
            a.home.feed.front = front;
            a.home.prioritize_art();
        }
        update_shelves(a);
    }

    fn publish_home_hero(&mut self, cx: &mut Context<Self>) {
        let home = &mut self.app().home;
        if !home.settings.hero_enabled {
            self.set_home_slides(Vec::new(), cx);
            return;
        }
        let Some(items) = home.catalog_slides() else {
            self.load_hero_details(cx);
            return;
        };
        if items.is_empty() {
            self.hero_from_collections(cx);
        } else {
            self.set_home_slides(items, cx);
        }
    }

    /// A Home whose catalogs offer no featured title takes them from the shown collections.
    fn hero_from_collections(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let home = &mut a.home;
        let sources = &home.feed.collection_sources;
        if sources.is_empty() {
            home.feed.from_collections = None;
            self.set_home_slides(Vec::new(), cx);
            return;
        }
        let key = format!(
            "{}|{}",
            home.settings.hide_unreleased_content,
            serde_json::to_string(sources).unwrap_or_default()
        );
        if let Some((known, items)) = &home.feed.from_collections
            && *known == key
        {
            if let Some(items) = items {
                let items = items.clone();
                self.set_home_slides(items, cx);
            }
            return;
        }
        let sources = sources.clone();
        home.feed.from_collections = Some((key.clone(), None));
        let settings = home.settings.clone();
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
                    *saved = Some(items);
                    v.publish_home_hero(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Home {
    /// None means the current banner is still waiting for its source.
    fn catalog_slides(&mut self) -> Option<Vec<MetaPreview>> {
        let (feed, settings) = (&self.feed, &self.settings);
        let rows = feed.definitions.iter().filter(|d| d.hero);
        let rails = rows.filter_map(|d| Some(feed.loaded.get(&d.id)?.first(settings)));
        self.hero_rails = rails.filter(|rail| !rail.items.is_empty()).collect();
        let items = slides(&self.hero_rails, &self.settings, self.featured());
        // A restored title can belong to the still-pending source. Keep it
        // until we know whether the current catalogs still offer it.
        if (!feed.hero_settled() && (items.is_empty() || !self.slides.is_empty()))
            || (items.is_empty()
                && !self.slides.is_empty()
                && feed
                    .definitions
                    .iter()
                    .any(|d| d.hero && feed.failed.contains(&d.id)))
        {
            return None;
        }
        Some(items)
    }

    fn prioritize_art(&self) {
        let Some(cache) = &self.feed.images else { return };
        let mut urls: Vec<_> = self.feed.front.iter().cloned().map(|url| (url, 1)).collect();
        let position = self.pager.index(self.slides.len());
        for (i, slide) in self.slides.iter().enumerate() {
            let rank = if i == position { 3 } else { 2 };
            if let Some(url) = slide.banner.as_ref().or(slide.poster.as_ref()) {
                urls.push((url.clone(), rank));
                urls.push((nuvio_metadata::tmdb::images::original_tmdb_image_url(url), rank));
            }
            if let Some(url) = &slide.logo {
                urls.push((url.clone(), rank));
            }
        }
        cache.prioritize(urls);
    }

    /// Serialize changes off the UI thread, including quick consecutive swipes.
    pub(super) fn remember_hero(&mut self) {
        let Some(cache) = self.feed.cache.clone() else {
            return;
        };
        let position = self.pager.index(self.slides.len());
        if self
            .feed
            .saved
            .as_ref()
            .is_some_and(|(slides, at)| slides == &self.slides && *at == position)
        {
            return;
        }
        self.prioritize_art();
        let slides = self.slides.clone();
        self.feed.saved = Some((slides.clone(), position));
        let before = self.feed.saving.take();
        self.feed.saving = Some(rt().spawn(async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            let _ = tokio::task::spawn_blocking(move || cache.write(slides, position)).await;
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Catalog;

    fn catalogs(names: &[&str]) -> Vec<Definition> {
        let one = |name: &&str| Definition {
            id: (*name).into(),
            catalog: Catalog::named("test", "Test", name, (*name).into()),
            shelf: !name.starts_with("hero"),
            hero: name.starts_with("hero"),
        };
        names.iter().map(one).collect()
    }
    fn feed(names: &[&str]) -> Feed {
        let mut feed = Feed::default();
        feed.definitions = catalogs(names);
        feed.loading = true;
        feed
    }
    fn answer(feed: &mut Feed, name: &str, titles: usize) {
        let titles = (0..titles).map(|n| MetaPreview {
            id: format!("{name}-{n}"),
            ..Default::default()
        });
        let rail = Arc::new(Rail {
            query: String::new(),
            genre: None,
            catalog: Catalog::named("test", "Test", name, name.into()),
            items: titles.collect(),
            more: false,
            skip: 0,
        });
        let row = Row {
            loaded: Loaded::of(rail.clone()),
            first: rail.items.len(),
            shown: rail,
        };
        feed.loaded.insert(name.into(), row);
    }
    fn names(feed: &mut Feed) -> Vec<String> {
        let shelves = feed.shelves();
        shelves.iter().map(|rail| rail.catalog.entry.id.clone()).collect()
    }

    #[test]
    fn first_hero_is_independent_and_survives_the_combined_shuffle() {
        let mut home = Home::default();
        home.feed = feed(&["a", "hero-slow", "hero-fast"]);
        assert!(home.catalog_slides().is_none());
        answer(&mut home.feed, "hero-fast", 32);
        home.slides = home.catalog_slides().unwrap();
        assert_eq!(home.slides.len(), 8);
        assert!(home.feed.shelves().is_empty());
        let shown = home.featured().unwrap().clone();
        answer(&mut home.feed, "hero-slow", 32);
        let combined = home.catalog_slides().unwrap();
        assert_eq!(combined.len(), 8);
        assert!(combined.contains(&shown));
        assert!(combined.iter().any(|m| m.id.starts_with("hero-slow")));
        // Even a title outside the new first eight is kept.
        let outside = home.hero_rails[0]
            .items
            .iter()
            .find(|m| !combined.contains(m))
            .unwrap()
            .clone();
        home.slides = vec![outside.clone()];
        assert!(home.catalog_slides().unwrap().contains(&outside));
    }

    #[test]
    fn restored_hero_waits_for_its_own_source_but_expires_if_removed() {
        let mut home = Home::default();
        home.feed = feed(&["hero-a", "hero-b"]);
        home.slides = vec![MetaPreview {
            id: "yesterday".into(),
            ..Default::default()
        }];
        answer(&mut home.feed, "hero-a", 1);
        assert!(home.catalog_slides().is_none());
        home.feed.failed.insert("hero-b".into());
        assert_eq!(home.catalog_slides().unwrap()[0].id, "hero-a-0");
    }

    #[test]
    fn the_first_rows_come_in_their_order_whichever_answers_first() {
        let mut feed = feed(&["a", "hero", "b", "c", "d", "e", "f"]);
        answer(&mut feed, "e", 1);
        answer(&mut feed, "b", 1);
        assert!(names(&mut feed).is_empty());
        answer(&mut feed, "a", 1);
        // The featured titles' own catalog is not waited for, and neither is an empty one.
        assert_eq!(names(&mut feed), ["a", "b"]);
        answer(&mut feed, "d", 0);
        assert_eq!(names(&mut feed), ["a", "b"]);
        feed.failed.insert("c".into());
        // From the fifth on they come as they are.
        assert_eq!(names(&mut feed), ["a", "b", "e"]);
        answer(&mut feed, "f", 1);
        assert_eq!(names(&mut feed), ["a", "b", "e", "f"]);
    }

    #[test]
    fn a_row_that_grew_still_has_the_titles_it_came_with() {
        let mut feed = feed(&["a"]);
        answer(&mut feed, "a", 5);
        let settings = HomeCatalogSettings::default();
        let row = feed.loaded.get_mut("a").unwrap();
        assert!(Arc::ptr_eq(&row.first(&settings), &row.shown));
        row.first = 2;
        let ids = |rail: Arc<Rail>| rail.items.iter().map(|item| item.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(row.first(&settings)), ["a-0", "a-1"]);
    }

    #[test]
    fn rows_that_were_shown_stay_when_an_addon_comes_before_them() {
        let mut feed = feed(&["a", "b"]);
        assert!(names(&mut feed).is_empty());
        for name in ["b", "a"] {
            answer(&mut feed, name, 1);
        }
        assert_eq!(names(&mut feed), ["a", "b"]);
        feed.definitions = catalogs(&["new", "a", "b"]);
        assert_eq!(names(&mut feed), ["a", "b"]);
        answer(&mut feed, "new", 1);
        assert_eq!(names(&mut feed), ["new", "a", "b"]);
    }

    #[test]
    fn a_home_without_catalogs_yet_does_not_count_as_shown() {
        let mut feed = feed(&[]);
        feed.loading = false;
        assert!(names(&mut feed).is_empty());
        feed.definitions = catalogs(&["a", "b"]);
        feed.loading = true;
        answer(&mut feed, "b", 1);
        assert!(names(&mut feed).is_empty());
    }
}
