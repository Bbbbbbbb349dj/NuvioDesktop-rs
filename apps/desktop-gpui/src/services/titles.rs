//! The details of titles that were read before (`MetaDetailsRepository.cachedMetaByRequestKey`). The
//! banner and the previews ask for them ahead, so most pages open without a wait.
use nuvio_core::meta::MetaDetails;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// The release keeps them until it ends. This app can stay open for days in the notification area.
const KEPT: Duration = Duration::from_secs(30 * 60);
const MOST: usize = 80;

struct Title {
    details: MetaDetails,
    read: Instant,
    used: Instant,
    stamp: u64,
}

#[derive(Default)]
pub(super) struct Titles(Mutex<HashMap<(String, String), Title>>);
impl Titles {
    /// What the details depend on besides the title.
    pub(super) fn stamp(parts: impl Hash) -> u64 {
        let mut hasher = DefaultHasher::new();
        parts.hash(&mut hasher);
        hasher.finish()
    }

    pub(super) fn get(&self, kind: &str, id: &str, stamp: u64) -> Option<MetaDetails> {
        let mut titles = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (kind.to_owned(), id.to_owned());
        let title = titles.get_mut(&key)?;
        if title.stamp != stamp || title.read.elapsed() > KEPT {
            titles.remove(&key);
            return None;
        }
        title.used = Instant::now();
        Some(title.details.clone())
    }

    pub(super) fn keep(&self, kind: &str, id: &str, stamp: u64, details: &MetaDetails) {
        let mut titles = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        let title = Title {
            details: details.clone(),
            read: now,
            used: now,
            stamp,
        };
        titles.insert((kind.to_owned(), id.to_owned()), title);
        if titles.len() > MOST {
            let oldest = titles.iter().min_by_key(|(_, title)| title.used);
            if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
                titles.remove(&oldest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_kept_until_what_it_depends_on_changes() {
        let titles = Titles::default();
        let details = MetaDetails {
            name: "Title".into(),
            ..Default::default()
        };
        let addons = Titles::stamp(("https://addon.example/manifest.json", "en"));
        titles.keep("movie", "tt1", addons, &details);
        assert_eq!(titles.get("movie", "tt1", addons).unwrap().name, "Title");
        assert!(titles.get("series", "tt1", addons).is_none());
        let others = Titles::stamp(("https://addon.example/manifest.json", "pt"));
        assert!(titles.get("movie", "tt1", others).is_none());
        // It is gone for good: the page would show what the old settings gave.
        assert!(titles.get("movie", "tt1", addons).is_none());
    }

    #[test]
    fn the_title_that_was_not_used_for_longest_makes_room() {
        let titles = Titles::default();
        for n in 0..=MOST {
            if n == MOST {
                assert!(titles.get("movie", "tt0", 1).is_some());
            }
            titles.keep("movie", &format!("tt{n}"), 1, &MetaDetails::default());
        }
        assert!(titles.get("movie", "tt0", 1).is_some());
        assert!(titles.get("movie", "tt1", 1).is_none());
    }
}
