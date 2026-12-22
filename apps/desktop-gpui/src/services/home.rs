//! Shared profile-driven Home feed decisions, independent of the renderer.
use super::{Catalog, Data, Rail, Result, err, now, settings};
use futures::{StreamExt, stream};
use nuvio_core::{
    collections::Collection,
    home_catalog::HomeCatalogSettings,
    meta::{MetaPreview, MetaTrailer},
    poster::PosterCardStyle,
};
use std::collections::HashSet;
use tokio::sync::mpsc::Sender;
const COLLECTION_SOURCE_LIMIT: usize = 6;
const COLLECTION_ITEMS_PER_SOURCE: usize = 8;
const REQUEST_BUDGET: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone)]
pub(super) struct Definition {
    pub(super) catalog: Catalog,
    pub(super) shelf: bool,
    pub(super) hero: bool,
}
pub(crate) struct HomeSpec {
    pub has_catalog_sources: bool,
    pub settings: HomeCatalogSettings,
    pub collections: Vec<Collection>,
    pub catalog_order: Vec<String>,
    pub collection_error: bool,
    pub trailers: bool,
    definitions: Vec<Definition>,
}
pub(crate) enum HomeEvent {
    Rail {
        position: usize,
        visible: bool,
        hero: bool,
        rail: Box<Rail>,
    },
    Failed,
    Fallback(Vec<MetaPreview>),
}
fn configured(catalogs: Vec<Catalog>, s: &HomeCatalogSettings, hero: &[String]) -> Vec<Definition> {
    let get = |c: &Catalog| {
        let key = settings::catalog_key(c);
        s.items.iter().find(|p| p.key == key)
    };
    let eligible = catalogs.into_iter().filter(|c| c.entry.shows_on_home());
    eligible
        .into_iter()
        .filter_map(|catalog| {
            let shelf = get(&catalog).is_none_or(|p| p.enabled);
            let hero = s.hero_enabled && hero.contains(&settings::catalog_key(&catalog));
            (shelf || hero).then_some(Definition { catalog, shelf, hero })
        })
        .collect()
}
pub(super) fn release_filter(rows: &mut Vec<MetaPreview>, s: &HomeCatalogSettings) {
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
        let has_catalog_sources =
            !catalogs.is_empty() || !self.addons().active_manifests().map_err(err)?.is_empty();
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
            definitions,
        })
    }

    pub(crate) async fn home_feed(self, spec: HomeSpec, tx: Sender<HomeEvent>) {
        use HomeEvent::*;
        let settings = spec.settings;
        let fetcher = self.clone();
        let mut prioritized: Vec<_> = spec.definitions.into_iter().enumerate().collect();
        prioritized.sort_by_key(|(_, definition)| !definition.hero);
        let requests = prioritized.into_iter().map(move |(position, def)| {
            let d = fetcher.clone();
            async move {
                let r = tokio::time::timeout(REQUEST_BUDGET, d.page(def.catalog, "", None, 0)).await;
                (position, def.shelf, def.hero, r.ok().and_then(Result::ok))
            }
        });
        let mut active = stream::iter(requests).buffer_unordered(4);
        let mut has_hero = false;
        while let Some((position, visible, hero, outcome)) = active.next().await {
            let event = if let Some(mut rail) = outcome {
                release_filter(&mut rail.items, &settings);
                has_hero |= hero && !rail.items.is_empty();
                Rail {
                    position,
                    visible,
                    hero,
                    rail: Box::new(rail),
                }
            } else {
                Failed
            };
            if tx.send(event).await.is_err() {
                return;
            }
        }
        if settings.hero_enabled && !has_hero {
            let mut sources = Vec::new();
            'collections: for collection in &spec.collections {
                for folder in &collection.folders {
                    for source in super::library::folder_sources(folder) {
                        if sources.len() == COLLECTION_SOURCE_LIMIT {
                            break 'collections;
                        }
                        sources.push(source);
                    }
                }
            }
            let results = stream::iter(sources.into_iter().map(move |source| {
                let d = self.clone();
                let settings = settings.clone();
                async move {
                    let mut rows = tokio::time::timeout(REQUEST_BUDGET, d.collection_page(vec![source]))
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .map(|p| p.items)
                        .unwrap_or_default();
                    rows.truncate(COLLECTION_ITEMS_PER_SOURCE);
                    release_filter(&mut rows, &settings);
                    rows
                }
            }))
            .buffered(4)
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
            let _ = tx.send(Fallback(merged)).await;
        }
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
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let work = tokio::spawn(data.home_feed(plan, tx));
        let first = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let HomeEvent::Rail {
            visible: true,
            hero: false,
            rail,
            ..
        } = first
        else {
            panic!("Fast shelf was not first")
        };
        assert_eq!(rail.items.len(), 1);
        assert_eq!(shelf_title(&rail, &pref), "A custom title");
        release.send(()).unwrap();
        let second = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let HomeEvent::Rail {
            visible: false,
            hero: true,
            rail,
            ..
        } = second
        else {
            panic!("Hidden hero was discarded")
        };
        assert_eq!(rail.items[0].name, "Slow");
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
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        data.home_feed(spec, tx).await;
        let HomeEvent::Fallback(items) = rx.recv().await.unwrap() else {
            panic!("Hidden shelf surfaced")
        };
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
