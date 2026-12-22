use super::{Data, MetaDetails};
use nuvio_storage::profile_setting_key;
use nuvio_trackers::{
    mdblist::{
        auth::unexpired_saved_account,
        sync::{MdbListItemType, MdbListSyncBucket, MdbListSyncSnapshot},
    },
    tracking::{TRAKT_SETTINGS_STORAGE_KEY, TrackingProviderId, TrackingSettings},
};

#[derive(Clone)]
pub(crate) struct CachedMovieRating {
    title_id: String,
    value: f64,
    valid_until: i64,
}

impl CachedMovieRating {
    pub(crate) fn value_at(&self, m: &MetaDetails, now: i64) -> Option<f64> {
        (m.kind == "movie" && m.id == self.title_id && now < self.valid_until).then_some(self.value)
    }
}

fn imdb(raw: &str) -> Option<&str> {
    raw.strip_prefix("tt")
        .filter(|s| (7..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
        .map(|_| raw)
}

impl Data {
    /// Display an already-owned snapshot, without asking the provider to authenticate or rate.
    pub(super) fn cached_personal_movie_rating(
        &self,
        m: &MetaDetails,
        now: i64,
    ) -> Option<CachedMovieRating> {
        if m.kind != "movie" || nuvio_core::library::is_server_item_id(Some(&m.id)) {
            return None;
        }
        let external = match m.imdb_id.as_deref() {
            Some(raw) => Some(imdb(raw)?),
            None => None,
        };
        let id = match (imdb(&m.id), external) {
            (Some(id), Some(other)) if id != other => return None,
            (Some(id), _) | (_, Some(id)) => id,
            _ => return None,
        };
        let read = |key| {
            self.db
                .get_setting(&profile_setting_key(key, self.profile))
                .ok()
                .flatten()
        };
        let settings = read(TRAKT_SETTINGS_STORAGE_KEY)?;
        if TrackingSettings::decode(Some(&settings)).rating_source != Some(TrackingProviderId::MdbList) {
            return None;
        }
        let (owner, valid_until) = unexpired_saved_account(&read("mdblist_auth_payload")?, now)?;
        let snap: MdbListSyncSnapshot = serde_json::from_str(&read("mdblist_sync_snapshot")?).ok()?;
        if snap.account_id != owner
            || !snap.is_initialized
            || snap.invalidated_buckets.contains(&MdbListSyncBucket::Ratings)
        {
            return None;
        }
        let ratings = snap.ratings?;
        let mut exact = ratings.iter().filter(|row| {
            row.kind == MdbListItemType::Movie
                && row.season.is_none()
                && row.episode.is_none()
                && row.media.ids.imdb.as_deref() == Some(id)
        });
        let value = exact.next()?.rating;
        if exact.next().is_some() || !(1.0..=10.0).contains(&value) {
            return None;
        }
        Some(CachedMovieRating {
            title_id: m.id.clone(),
            value,
            valid_until,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;
    #[test]
    fn cached_movie_rating_requires_unexpired_same_profile_exact_movie() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let data = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 2).unwrap();
        let movie = MetaDetails {
            kind: "movie".into(),
            id: "tt1234567".into(),
            ..Default::default()
        };
        let set = |key, value: serde_json::Value| {
            db.set_setting(&profile_setting_key(key, 1), &value.to_string())
                .unwrap()
        };
        set(TRAKT_SETTINGS_STORAGE_KEY, json!({"ratingSource":"MDBLIST"}));
        set(
            "mdblist_auth_payload",
            json!({
                "tokens":{"accessToken":"fixture","refreshToken":"fixture","expiresAtEpochMs":500},
                "user":{"user_id":41,"is_supporter":false}
            }),
        );
        let get = |now| {
            data.cached_personal_movie_rating(&movie, now)
                .and_then(|r| r.value_at(&movie, now))
        };
        for (owner, kind, id, expected) in [
            (42, "MOVIE", "tt1234567", None),
            (41, "SHOW", "tt1234567", None),
            (41, "MOVIE", "tt7654321", None),
            (41, "MOVIE", "tt1234567", Some(8.5)),
        ] {
            set(
                "mdblist_sync_snapshot",
                json!({"accountId":owner,"isInitialized":true,"ratings":[
                    {"type":kind,"media":{"ids":{"imdb":id}},"rating":8.5,"ratedAt":"2026-01-01T00:00:00Z"}
                ]}),
            );
            assert_eq!(get(100), expected);
        }
        assert_eq!(get(500), None);
        assert!(other.cached_personal_movie_rating(&movie, 100).is_none());
        let conflicting = MetaDetails {
            imdb_id: Some("tt7654321".into()),
            ..movie.clone()
        };
        assert!(data.cached_personal_movie_rating(&conflicting, 100).is_none());
        set(TRAKT_SETTINGS_STORAGE_KEY, json!({"ratingSource":"SIMKL"}));
        assert_eq!(get(100), None);
    }
}
