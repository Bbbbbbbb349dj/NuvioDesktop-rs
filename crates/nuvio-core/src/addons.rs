//! Stremio addon models (`AddonModels.kt`).

use serde::{Deserialize, Serialize};

pub const ADDON_PLAYER_RESOURCE: &str = "player";
pub const ADDON_LIBRARY_RESOURCE: &str = "library";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub logo_url: Option<String>,
    pub resources: Vec<AddonResource>,
    pub types: Vec<String>,
    pub id_prefixes: Vec<String>,
    pub catalogs: Vec<AddonCatalog>,
    pub behavior_hints: AddonBehaviorHints,
    pub transport_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonResource {
    pub name: String,
    pub types: Vec<String>,
    pub id_prefixes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonCatalog {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    pub name: String,
    pub extra: Vec<AddonExtraProperty>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonExtraProperty {
    pub name: String,
    pub is_required: bool,
    pub options: Vec<String>,
    pub options_limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonBehaviorHints {
    pub configurable: bool,
    pub configuration_required: bool,
    pub adult: bool,
    pub p2p: bool,
}

impl AddonManifest {
    /// `supportsResource(name, type, id)`.
    pub fn supports_resource(&self, name: &str, kind: &str, id: &str) -> bool {
        self.resources.iter().any(|resource| {
            resource.name == name
                && resource.types.iter().any(|t| t == kind)
                && (resource.id_prefixes.is_empty()
                    || resource
                        .id_prefixes
                        .iter()
                        .any(|prefix| id.starts_with(prefix.as_str())))
        })
    }

    /// Tracking addons (player/library resources) need explicit consent before install.
    pub fn is_tracking_addon(&self) -> bool {
        self.resources
            .iter()
            .any(|r| r.name == ADDON_PLAYER_RESOURCE || r.name == ADDON_LIBRARY_RESOURCE)
    }
}

impl AddonCatalog {
    pub fn extra(&self, name: &str) -> Option<&AddonExtraProperty> {
        self.extra.iter().find(|extra| extra.name == name)
    }

    /// Catalogs that need an extra value (other than `skip`) cannot be shown on Home.
    pub fn has_required_extra(&self) -> bool {
        self.extra
            .iter()
            .any(|extra| extra.is_required && extra.name != "skip")
    }

    pub fn supports_extra(&self, name: &str) -> bool {
        self.extra(name).is_some()
    }
}

/// An installed addon (`ManagedAddon`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedAddon {
    pub manifest_url: String,
    pub manifest: Option<AddonManifest>,
    pub user_set_name: Option<String>,
    pub enabled: bool,
    pub is_refreshing: bool,
    pub error_message: Option<String>,
}

impl ManagedAddon {
    pub fn pending(manifest_url: impl Into<String>, enabled: bool) -> Self {
        Self {
            manifest_url: manifest_url.into(),
            manifest: None,
            user_set_name: None,
            enabled,
            is_refreshing: false,
            error_message: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.enabled && self.manifest.is_some()
    }

    /// `displayTitle`: user name, then manifest name, then the last URL path segment.
    pub fn display_title(&self) -> String {
        let manifest_name = self.manifest.as_ref().map(|m| m.name.as_str());
        if let Some(name) = self
            .user_set_name
            .as_deref()
            .filter(|name| !name.trim().is_empty() && Some(*name) != manifest_name)
        {
            return name.to_string();
        }
        if let Some(name) = manifest_name {
            return name.to_string();
        }
        let path = self.manifest_url.split('?').next().unwrap_or_default();
        match path.rsplit('/').next() {
            Some(last) if !last.is_empty() => last.to_string(),
            _ => "Addon".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> AddonManifest {
        AddonManifest {
            id: "org.example".into(),
            name: "Example".into(),
            description: String::new(),
            version: "1.0.0".into(),
            logo_url: None,
            resources: vec![
                AddonResource {
                    name: "meta".into(),
                    types: vec!["movie".into(), "series".into()],
                    id_prefixes: vec!["tt".into()],
                },
                AddonResource {
                    name: "stream".into(),
                    types: vec!["movie".into()],
                    id_prefixes: Vec::new(),
                },
            ],
            types: vec!["movie".into(), "series".into()],
            id_prefixes: vec!["tt".into()],
            catalogs: Vec::new(),
            behavior_hints: AddonBehaviorHints::default(),
            transport_url: "https://example.invalid/manifest.json".into(),
        }
    }

    #[test]
    fn resource_support_checks_type_and_prefix() {
        let m = manifest();
        assert!(m.supports_resource("meta", "series", "tt123"));
        assert!(!m.supports_resource("meta", "series", "kitsu:1"));
        assert!(m.supports_resource("stream", "movie", "anything"));
        assert!(!m.supports_resource("stream", "series", "tt1"));
        assert!(!m.is_tracking_addon());
    }

    #[test]
    fn display_title_prefers_user_name_then_manifest_then_url() {
        let mut addon = ManagedAddon::pending("https://host.invalid/path/manifest.json?x=1", true);
        assert_eq!(addon.display_title(), "manifest.json");
        addon.manifest = Some(manifest());
        assert_eq!(addon.display_title(), "Example");
        addon.user_set_name = Some("Mine".into());
        assert_eq!(addon.display_title(), "Mine");
        addon.user_set_name = Some("Example".into());
        assert_eq!(addon.display_title(), "Example");
        assert!(addon.is_active());
    }
}
