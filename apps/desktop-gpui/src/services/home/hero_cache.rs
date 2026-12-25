//! Only the last featured title is needed to draw Home before the catalogs answer.
//! The existing account image cache owns the actual pictures.
use super::{Data, HomeSpec, MetaPreview, now};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::PathBuf,
};

const DAY: i64 = 24 * 60 * 60 * 1000;
const LIMIT: usize = 64 * 1024;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HeroCache {
    file: PathBuf,
    scope: u64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    scope: u64,
    at: i64,
    item: MetaPreview,
}

impl HeroCache {
    pub(crate) fn for_home(data: &Data, spec: &HomeSpec) -> Option<Self> {
        if !spec.settings.hero_enabled {
            return None;
        }
        let dir = data.images.as_ref()?.dir();
        let mut hash = DefaultHasher::new();
        data.addon_profile.hash(&mut hash);
        spec.settings.hide_unreleased_content.hash(&mut hash);
        for d in spec.definitions.iter().filter(|d| d.hero) {
            d.id.hash(&mut hash);
        }
        // A collection can supply the banner when no catalog has titles.
        serde_json::to_string(&spec.collection_sources)
            .ok()?
            .hash(&mut hash);
        Some(Self {
            file: dir.join(format!("home-hero-{}.json", data.profile)),
            scope: hash.finish(),
        })
    }

    pub(crate) fn read(&self) -> Option<MetaPreview> {
        let file = std::fs::File::open(&self.file).ok()?;
        let mut bytes = Vec::new();
        file.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() > LIMIT {
            return None;
        }
        let saved: Saved = serde_json::from_slice(&bytes).ok()?;
        (self.scope == saved.scope && (0..DAY).contains(&now().saturating_sub(saved.at)))
            .then_some(saved.item)
    }

    pub(crate) fn write(&self, item: Option<MetaPreview>) -> std::io::Result<()> {
        let Some(item) = item else {
            return std::fs::remove_file(&self.file);
        };
        let bytes = serde_json::to_vec(&Saved {
            scope: self.scope,
            at: now(),
            item,
        })?;
        if bytes.len() > LIMIT {
            return std::fs::remove_file(&self.file);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(self.file.parent().unwrap())?;
        tmp.write_all(&bytes)?;
        tmp.persist(&self.file)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn startup_cache_is_local_to_the_profile_and_hero_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let mut data = Data::new(Arc::new(nuvio_storage::Database::open_in_memory().unwrap()), 1, 1).unwrap();
        data.images = Some(
            nuvio_net::ImageCache::new(
                nuvio_net::HttpClient::new(Default::default()).unwrap(),
                dir.path(),
                1024,
            )
            .unwrap(),
        );
        let mut spec = data.native_home_spec().unwrap();
        let cache = HeroCache::for_home(&data, &spec).unwrap();
        let item = MetaPreview {
            id: "hero".into(),
            banner: Some("https://example.org/a.jpg".into()),
            ..Default::default()
        };
        cache.write(Some(item.clone())).unwrap();
        assert_eq!(
            HeroCache::for_home(&data, &spec).unwrap().read(),
            Some(item.clone())
        );
        data.profile = 2;
        assert!(HeroCache::for_home(&data, &spec).unwrap().read().is_none());
        data.profile = 1;
        spec.definitions.push(super::super::Definition {
            id: "new".into(),
            catalog: crate::services::Catalog::named("a", "A", "b", "B".into()),
            shelf: true,
            hero: true,
        });
        assert!(HeroCache::for_home(&data, &spec).unwrap().read().is_none());
        spec.settings.hero_enabled = false;
        assert!(HeroCache::for_home(&data, &spec).is_none());
        let old = Saved {
            item,
            scope: cache.scope,
            at: now() - DAY,
        };
        std::fs::write(&cache.file, serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(cache.read().is_none());
        std::fs::write(&cache.file, b"broken").unwrap();
        assert!(cache.read().is_none());
        cache.write(None).unwrap();
        assert!(!cache.file.exists());
    }
}
