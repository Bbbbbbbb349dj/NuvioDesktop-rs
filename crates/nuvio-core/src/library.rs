//! Local library items (`LibraryModels.kt`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};

use crate::meta::{MetaDetails, MetaPreview, PosterShape};

fn poster_shape_lenient<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PosterShape, D::Error> {
    // NuvioDesktop stores the Kotlin constant (`Poster`, `Landscape`); accept any case.
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(PosterShape::from_addon(value.as_deref()))
}

/// `ServerItemRef.PREFIX`: video/library ids owned by a media server connection.
pub const SERVER_ITEM_PREFIX: &str = "srv1:";

/// `ServerItemRef.isServerId`.
pub fn is_server_item_id(id: Option<&str>) -> bool {
    id.is_some_and(|id| id.starts_with(SERVER_ITEM_PREFIX))
}

/// A saved title. Field names match NuvioDesktop's `LibraryItem` JSON so its `library_<id>`
/// payload can be imported as is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryItem {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub poster: Option<String>,
    pub banner: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub imdb_rating: Option<String>,
    pub genres: Vec<String>,
    #[serde(deserialize_with = "poster_shape_lenient")]
    pub poster_shape: PosterShape,
    pub addon_base_url: Option<String>,
    /// The provider lists holding the item (`listKeys`).
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub list_keys: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trakt_rank: Option<i32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub list_ranks: BTreeMap<String, i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tmdb_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trakt_id: Option<i64>,
    /// The provider's media category (e.g. "anime") while `type` stays movie/series.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_poster_url: Option<String>,
    pub landscape_poster: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking_provider_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking_provider_item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking_source_url: Option<String>,
    pub saved_at_epoch_ms: i64,
}

impl LibraryItem {
    pub fn key(&self) -> String {
        format!("{}:{}", self.kind, self.id)
    }

    pub fn from_preview(item: &MetaPreview, saved_at_epoch_ms: i64) -> Self {
        Self {
            id: item.id.clone(),
            kind: item.kind.clone(),
            name: item.name.clone(),
            poster: item.poster.clone(),
            banner: item.banner.clone(),
            logo: item.logo.clone(),
            description: item.description.clone(),
            release_info: item.release_info.clone(),
            imdb_rating: item.imdb_rating.clone(),
            genres: item.genres.clone(),
            poster_shape: item.poster_shape,
            imdb_id: item.id.starts_with("tt").then(|| item.id.clone()),
            landscape_poster: item.landscape_poster.clone(),
            saved_at_epoch_ms,
            ..Self::default()
        }
    }

    pub fn from_details(meta: &MetaDetails, saved_at_epoch_ms: i64) -> Self {
        Self {
            id: meta.id.clone(),
            kind: meta.kind.clone(),
            name: meta.name.clone(),
            poster: meta.poster.clone(),
            banner: meta.background.clone(),
            logo: meta.logo.clone(),
            description: meta.description.clone(),
            release_info: meta.release_info.clone(),
            imdb_rating: meta.imdb_rating.clone(),
            genres: meta.genres.clone(),
            poster_shape: PosterShape::Poster,
            imdb_id: meta.id.starts_with("tt").then(|| meta.id.clone()),
            saved_at_epoch_ms,
            ..Self::default()
        }
    }

    pub fn to_preview(&self) -> MetaPreview {
        MetaPreview {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            poster: self.poster.clone(),
            banner: self.banner.clone(),
            logo: self.logo.clone(),
            poster_shape: self.poster_shape,
            description: self.description.clone(),
            release_info: self.release_info.clone(),
            imdb_rating: self.imdb_rating.clone(),
            genres: self.genres.clone(),
            landscape_poster: self.landscape_poster.clone(),

            ..MetaPreview::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_nuvio_desktop_library_json() {
        let json = r#"{"id":"tt1","type":"series","name":"Show","posterShape":"Landscape",
            "genres":["Drama"],"listKeys":["x"],"savedAtEpochMs":1700000000000,"unknown":1}"#;
        let item: LibraryItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.key(), "series:tt1");
        assert_eq!(item.poster_shape, PosterShape::Landscape);
        assert_eq!(item.saved_at_epoch_ms, 1_700_000_000_000);
        assert_eq!(item.to_preview().genres, vec!["Drama"]);
    }
}
