//! Shared profile-driven Home feed decisions, independent of the renderer.
use super::{Catalog, Data, Rail, Result, err, now, settings};
use futures::{StreamExt, stream};
use nuvio_core::{
    collections::Collection,
    home_catalog::HomeCatalogSettings,
    meta::{MetaPreview, MetaTrailer},
    poster::PosterCardStyle,
};
use std::{collections::HashSet, hash::Hasher, sync::Arc};
use tokio::sync::mpsc::Sender;
const COLLECTION_SOURCE_LIMIT: usize = 6;
const COLLECTION_ITEMS_PER_SOURCE: usize = 8;
const REQUESTS_AT_ONCE: usize = 4;
/// A Home row holds this many titles, from at most this many pages.
pub(crate) const ROW_ITEMS: usize = 64;
const ROW_PAGES: u8 = 4;

/// One catalog of Home, as a row, as a source of the featured titles or both.
#[derive(Clone)]
pub(crate) struct Definition {
    /// Changes with everything that changes what the catalog answers, so that a loaded row is
    /// reused exactly while it is still the same.
    pub(crate) id: Arc<str>,
    pub(crate) catalog: Catalog,
    pub(crate) shelf: bool,
    pub(crate) hero: bool,
}
pub(crate) struct HomeSpec {
    pub has_catalog_sources: bool,
    pub settings: HomeCatalogSettings,
    pub collections: Vec<Collection>,
    pub catalog_order: Vec<String>,
    pub collection_error: bool,
    pub trailers: bool,
    pub banner: super::ratings::BannerRatings,
    /// The addresses and versions of the addons in use.
    pub addons: Vec<(String, String)>,
    pub definitions: Vec<Definition>,
}
/// The part of a catalog that has loaded so far.
#[derive(Clone)]
pub(crate) struct Loaded {
    pub(crate) rail: Arc<Rail>,
    pages: u8,
}
impl Loaded {
    fn unfinished(&self) -> bool {
        self.rail.more
            && !self.rail.items.is_empty()
            && self.rail.items.len() < ROW_ITEMS
            && self.pages < ROW_PAGES
    }
}
pub(crate) struct Request {
    pub(crate) definition: Definition,
    /// What an earlier load left; only the rest of it is asked for.
    pub(crate) loaded: Option<Loaded>,
}
pub(crate) enum HomeEvent {
    Loaded(Arc<str>, Loaded),
    Failed(Arc<str>),
    /// Every catalog has answered. What follows only makes the rows longer.
    Settled,
}
fn definition_id(catalog: &Catalog) -> Arc<str> {
    let mut hash = std::hash::DefaultHasher::new();
    let manifest = &catalog.manifest;
    for part in [
        manifest.transport_url.as_str(),
        &manifest.version,
        &serde_json::to_string(&catalog.entry).unwrap_or_default(),
    ] {
        hash.write(part.as_bytes());
        hash.write_u8(0xff);
    }
    format!("{}|{:x}", settings::catalog_key(catalog), hash.finish()).into()
}
fn configured(catalogs: Vec<Catalog>, s: &HomeCatalogSettings, hero: &[String]) -> Vec<Definition> {
    let mut seen = HashSet::new();
    catalogs
        .into_iter()
        .filter(|c| c.entry.shows_on_home())
        .filter_map(|catalog| {
            let key = settings::catalog_key(&catalog);
            let shelf = s.items.iter().find(|p| p.key == key).is_none_or(|p| p.enabled);
            let hero = s.hero_enabled && hero.contains(&key);
            (seen.insert(key) && (shelf || hero)).then(|| Definition {
                id: definition_id(&catalog),
                catalog,
                shelf,
                hero,
            })
        })
        .collect()
}
pub(crate) fn release_filter(rows: &mut Vec<MetaPreview>, s: &HomeCatalogSettings) {
    if !s.hide_unreleased_content {
        return;
    }
    let today = nuvio_core::release_date::today_iso_date();
    let stamp = now();
    rows.retain(|m| {
        !nuvio_core::release_date::is_unreleased(
            m.raw_release_date.as_deref(),
            m.release_info.as_deref(),
            &today,
            stamp,
        )
    });
}
pub(crate) fn shelf_title(rail: &Rail, s: &HomeCatalogSettings) -> String {
    let key = settings::catalog_key(&rail.catalog);
    if let Some(title) = s
        .items
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.custom_title.trim())
        .filter(|t| !t.is_empty())
    {
        return title.to_owned();
    }
    let label = rail.catalog.entry.name.trim();
    let label = if label.is_empty() {
        rail.catalog.manifest.name.trim()
    } else {
        label
    };
    if !s.show_catalog_type {
        return label.into();
    }
    let kind = match rail.catalog.entry.kind.as_str() {
        "movie" => "Movies",
        "series" => "Series",
        "anime" => "Anime",
        "channel" => "Channels",
        "tv" => "TV",
        other => other,
    };
    if kind.is_empty() {
        label.into()
    } else {
        format!("{label} • {kind}")
    }
}
impl Data {
    pub(crate) fn home_trailer_links(&self) -> Result<bool> {
        let v = self
            .db
            .get_setting(&nuvio_storage::profile_setting_key(
                "poster_card_style",
                self.profile,
            ))
            .map_err(err)?;
        Ok(PosterCardStyle::decode(v.as_deref()).home_hero_trailer_enabled)
    }

    pub(crate) fn set_home_trailer_links(&self, enabled: bool) -> Result<bool> {
        self.edit_poster(super::poster::Edit::HeroLink(enabled))
            .map(|prefs| prefs.home_hero_trailer_enabled)
    }

    pub(crate) fn native_home_spec(&self) -> Result<HomeSpec> {
        let settings = self.native_home_settings()?;
        let mut catalogs = self.catalogs()?;
        let hero = self.native_home_hero_sources(&catalogs)?;
        let (mut collections, collection_error) = match self.collections() {
            Ok(rows) => (rows, false),
            Err(_) => (vec![], true),
        };
        // Rank full real definitions before applying visibility/title filters. A malformed
        // or ambiguous saved ordering must not prevent the existing Home feed from loading.
        let catalog_order =
            super::catalog_settings::home_order(&settings, &catalogs, &collections).unwrap_or_default();
        settings::order_catalogs(&settings, &mut catalogs);
        let addons = self.addons().active_manifests().map_err(err)?;
        let has_catalog_sources = !catalogs.is_empty() || !addons.is_empty();
        let definitions = configured(catalogs, &settings, &hero);
        collections.retain(|c| {
            settings
                .items
                .iter()
                .find(|p| p.key == format!("collection_{}", c.id))
                .is_none_or(|p| p.enabled)
        });
        for collection in &mut collections {
            if let Some(title) = settings
                .items
                .iter()
                .find(|p| p.key == format!("collection_{}", collection.id))
                .map(|p| p.custom_title.trim())
                .filter(|t| !t.is_empty())
            {
                collection.title = title.into();
            }
        }
        Ok(HomeSpec {
            has_catalog_sources,
            settings,
            collections,
            catalog_order,
            collection_error,
            trailers: self.home_trailer_links()?,
            banner: self.banner_ratings()?,
            addons: addons
                .into_iter()
                .map(|addon| (addon.transport_url, addon.version))
                .collect(),
            definitions,
        })
    }

    /// Loads the first page of every catalog, four at a time, then the rest of the rows shown.
    pub(crate) async fn home_feed(self, requests: Vec<Request>, tx: Sender<HomeEvent>) {
        let first = requests.iter().filter(|r| r.loaded.is_none()).map(|r| {
            let (d, catalog, id) = (
                self.clone(),
                r.definition.catalog.clone(),
                r.definition.id.clone(),
            );
            async move { (id, d.page(catalog, "", None, 0).await) }
        });
        let mut rows: Vec<_> = requests
            .iter()
            .map(|r| (r.definition.id.clone(), r.definition.shelf, r.loaded.clone()))
            .collect();
        let mut answers = stream::iter(first.collect::<Vec<_>>()).buffer_unordered(REQUESTS_AT_ONCE);
        while let Some((id, answer)) = answers.next().await {
            let event = match answer {
                Ok(rail) => {
                    let loaded = Loaded {
                        rail: Arc::new(rail),
                        pages: 1,
                    };
                    if let Some(row) = rows.iter_mut().find(|(row, ..)| *row == id) {
                        row.2 = Some(loaded.clone());
                    }
                    HomeEvent::Loaded(id, loaded)
                }
                Err(_) => HomeEvent::Failed(id),
            };
            if tx.send(event).await.is_err() {
                return;
            }
        }
        if tx.send(HomeEvent::Settled).await.is_err() {
            return;
        }
        let rest: Vec<_> = rows
            .into_iter()
            .filter_map(|(id, shelf, loaded)| Some((id, loaded.filter(|l| shelf && l.unfinished())?)))
            .collect();
        for batch in rest.chunks(REQUESTS_AT_ONCE) {
            let longer = futures::future::join_all(batch.iter().map(|(id, loaded)| {
                let (d, id, loaded) = (self.clone(), id.clone(), loaded.clone());
                async move { (id, d.rest_of_row(loaded).await) }
            }))
            .await;
            for (id, loaded) in longer {
                if let Some(loaded) = loaded
                    && tx.send(HomeEvent::Loaded(id, loaded)).await.is_err()
                {
                    return;
                }
            }
        }
    }

    /// The row with its next pages; `None` when nothing came of them.
    async fn rest_of_row(&self, mut row: Loaded) -> Option<Loaded> {
        let before = row.pages;
        while row.unfinished() {
            let rail = &row.rail;
            let Ok(page) = self
                .page(rail.catalog.clone(), "", rail.genre.clone(), rail.skip)
                .await
            else {
                break;
            };
            Arc::make_mut(&mut row.rail).append(page);
            row.pages += 1;
        }
        (row.pages > before).then_some(row)
    }

    /// Featured titles from the collections, for a Home whose own catalogs offer none.
    pub(crate) async fn collection_hero(
        self,
        collections: Vec<Collection>,
        settings: HomeCatalogSettings,
    ) -> Vec<MetaPreview> {
        let sources: Vec<_> = collections
            .iter()
            .flat_map(|collection| &collection.folders)
            .flat_map(super::library::folder_sources)
            .take(COLLECTION_SOURCE_LIMIT)
            .collect();
        let results = stream::iter(sources.into_iter().map(|source| {
            let (d, settings) = (&self, &settings);
            async move {
                let mut rows = d
                    .collection_page(vec![source])
                    .await
                    .map(|p| p.items)
                    .unwrap_or_default();
                rows.truncate(COLLECTION_ITEMS_PER_SOURCE);
                release_filter(&mut rows, settings);
                rows
            }
        }))
        .buffered(REQUESTS_AT_ONCE)
        .collect::<Vec<_>>()
        .await;
        let mut merged = Vec::new();
        let mut seen = HashSet::new();
        for i in 0..COLLECTION_ITEMS_PER_SOURCE {
            for items in &results {
                if let Some(item) = items.get(i)
                    && seen.insert(item.stable_key())
                {
                    merged.push(item.clone());
                }
            }
        }
        merged.truncate(8);
        merged
    }
}

/// Construct the public, first-party watch URL from a valid provider-advertised video ID.
/// Do not open a metadata-supplied arbitrary URL or perform any extraction/authentication.
pub(crate) fn public_trailer_url(trailers: &[MetaTrailer]) -> Option<String> {
    let mut eligible = Vec::new();
    for t in trailers {
        if t.site.trim().eq_ignore_ascii_case("youtube")
            && t.key.len() == 11
            && t.key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            let mut c = t.clone();
            c.url = None;
            eligible.push(c);
        }
    }
    let trailer = nuvio_core::hero_trailer::select_hero_trailer(&eligible)?;
    Some(format!("https://www.youtube.com/watch?v={}", trailer.key))
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        sync::{Arc, mpsc},
        time::{Duration, Instant},
    };
    pub(crate) fn source(
        data: &Data,
        id: &str,
        label: &str,
        slow: Option<mpsc::Receiver<()>>,
    ) -> std::thread::JoinHandle<()> {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let manifest = serde_json::json!({"id":id,"name":label,"version":"1.0.0","types":["movie"],
            "resources":["catalog"],"catalogs":[{"type":"movie","id":"featured","name":label}]})
        .to_string();
        data.addons()
            .install_inspected(
                nuvio_addons::parse_manifest(&format!("{base}/manifest.json"), &manifest).unwrap(),
                true,
            )
            .unwrap();
        let name = label.to_owned();
        std::thread::spawn(move || {
            let start = Instant::now();
            let (mut client, _) = loop {
                match l.accept() {
                    Ok(session) => break session,
                    Err(_) if start.elapsed() < Duration::from_secs(8) => {
                        std::thread::sleep(Duration::from_millis(8))
                    }
                    Err(_) => return,
                }
            };
            client.set_nonblocking(false).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reader = BufReader::new(&client);
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            assert!(line.starts_with("GET /catalog/movie/featured.json"), "{line}");
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
            }
            if let Some(wait) = slow {
                let _ = wait.recv_timeout(Duration::from_secs(8));
            }
            let body=serde_json::json!({"metas":[{"id":format!("tt-{name}"),"type":"movie","name":name},{"id":"tomorrow","type":"movie","name":"Unreleased","released":"2099-12-01T12:00:00Z"}]}).to_string();
            let _ = write!(
                client,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        })
    }

    fn requests(plan: HomeSpec) -> Vec<Request> {
        let request = |definition| Request {
            definition,
            loaded: None,
        };
        plan.definitions.into_iter().map(request).collect()
    }

    #[tokio::test]
    async fn home_feed_publishes_fast_shelf_while_slow_hidden_hero_is_pending() {
        let data = Data::new(Arc::new(nuvio_storage::Database::open_in_memory().unwrap()), 1, 1).unwrap();
        let (release, gate) = mpsc::channel();
        let slow = source(&data, "fixture.slow", "Slow", Some(gate));
        let fast = source(&data, "fixture.fast", "Fast", None);
        data.db.set_setting(&nuvio_storage::profile_setting_key("home_catalog_settings",1),
            r#"{"hideUnreleasedContent":true,"items":[{"key":"fixture.slow:movie:featured","enabled":false,"heroSourceEnabled":true,"order":0},{"key":"fixture.fast:movie:featured","enabled":true,"heroSourceEnabled":false,"order":1,"customTitle":"A custom title"}]}"#).unwrap();
        let plan = data.native_home_spec().unwrap();
        let pref = plan.settings.clone();
        let rows = plan.definitions.clone();
        assert!(!rows[0].shelf && rows[0].hero && rows[1].shelf && !rows[1].hero);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let work = tokio::spawn(data.home_feed(requests(plan), tx));
        let first = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let HomeEvent::Loaded(id, row) = first else {
            panic!("Fast shelf was not first")
        };
        assert_eq!(id, rows[1].id);
        let mut items = row.rail.items.clone();
        release_filter(&mut items, &pref);
        assert_eq!(items.len(), 1);
        assert_eq!(shelf_title(&row.rail, &pref), "A custom title");
        release.send(()).unwrap();
        let second = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let HomeEvent::Loaded(id, row) = second else {
            panic!("Hidden hero was discarded")
        };
        assert_eq!(id, rows[0].id);
        assert_eq!(row.rail.items[0].name, "Slow");
        assert!(matches!(rx.recv().await, Some(HomeEvent::Settled)));
        assert!(rx.recv().await.is_none());
        work.await.unwrap();
        slow.join().unwrap();
        fast.join().unwrap();
    }
    #[tokio::test]
    async fn home_collection_fallback_uses_enabled_collections_without_resurrecting_hidden_shelves() {
        let data = Data::new(Arc::new(nuvio_storage::Database::open_in_memory().unwrap()), 1, 1).unwrap();
        let reply = source(&data, "fixture.collect", "Collection artwork", None);
        data.db.set_setting(&nuvio_storage::profile_setting_key("collections_json",1),
          r#"[{"id":"c","title":"Collection","folders":[{"id":"f","title":"Folder","catalogSources":[{"addonId":"fixture.collect","type":"movie","catalogId":"featured"}]}]}]"#).unwrap();
        data.db.set_setting(&nuvio_storage::profile_setting_key("home_catalog_settings",1),
          r#"{"hideUnreleasedContent":true,"items":[{"key":"fixture.collect:movie:featured","enabled":false,"heroSourceEnabled":false,"order":0}]}"#).unwrap();
        let spec = data.native_home_spec().unwrap();
        assert!(spec.definitions.is_empty());
        assert_eq!(spec.collections.len(), 1);
        let items = data.collection_hero(spec.collections, spec.settings).await;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Collection artwork");
        reply.join().unwrap();
    }
    #[test]
    fn home_limits_trailer_links_to_first_party_watch_urls_and_preserves_poster_storage() {
        let data = Data::new(Arc::new(nuvio_storage::Database::open_in_memory().unwrap()), 2, 1).unwrap();
        let key = nuvio_storage::profile_setting_key("poster_card_style", 2);
        data.db
            .set_setting(
                &key,
                r#"{"homeHeroTrailerEnabled":false,"futureSettings":{"keep":true}}"#,
            )
            .unwrap();
        assert!(!data.home_trailer_links().unwrap());
        data.set_home_trailer_links(true).unwrap();
        assert!(data.home_trailer_links().unwrap());
        assert!(
            data.db
                .get_setting(&key)
                .unwrap()
                .unwrap()
                .contains("futureSettings")
        );
        let malicious = MetaTrailer {
            key: "https://other.invalid/video".into(),
            site: "YouTube".into(),
            ..Default::default()
        };
        assert!(public_trailer_url(&[malicious]).is_none());
        let legit = MetaTrailer {
            key: "aB_4-56cdEf".into(),
            site: "YouTube".into(),
            kind: "Trailer".into(),
            url: Some("https://other.invalid/video".into()),
            ..Default::default()
        };
        assert_eq!(
            public_trailer_url(&[legit]).as_deref(),
            Some("https://www.youtube.com/watch?v=aB_4-56cdEf")
        );
    }
}
