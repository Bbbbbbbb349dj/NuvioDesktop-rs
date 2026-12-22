//! Saved plugin inventory only. Neither this view nor its consent controls read or execute
//! scraper code, settings layouts, or remote repository resources.
pub(crate) mod preview;
use super::{Data, Result, err};
use nuvio_core::plugins::{MAX_NATIVE_PLUGIN_INVENTORY_BYTES, StoredPluginsState, stored_plugin_state_key};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Weak},
};

const MAX_REPOSITORIES: usize = 64;
const MAX_PROVIDERS: usize = 256;

#[derive(Clone)]
pub struct Inventory {
    pub fallback_enabled: bool,
    pub group_by_repository: bool,
    pub inherited: bool,
    pub repositories: Vec<Repository>,
    pub capped: bool,
}

#[derive(Clone)]
pub struct Repository {
    pub removal: Option<RepositoryKey>,
    pub title: String,
    pub host: String,
    pub version: Option<String>,
    pub providers: Vec<Provider>,
}

#[derive(Clone)]
pub struct RepositoryKey {
    expected: nuvio_core::plugins::StoredPluginRemoval,
    owner: i32,
    account: Weak<nuvio_storage::Database>,
}

#[derive(Clone)]
pub struct Provider {
    pub title: String,
    pub version: Option<String>,
    pub kinds: Vec<&'static str>,
    pub in_manifest: bool,
    pub fallback_enabled: bool,
    pub exposes_settings: bool,
    pub key: ProviderKey,
}

#[derive(Clone)]
pub struct ProviderKey {
    id: String,
    repository: String,
    owner: i32,
    account: Weak<nuvio_storage::Database>,
}

#[derive(Clone)]
pub enum Revoke {
    All,
    Provider(ProviderKey),
}

fn visible_title(raw: &str, fallback: &str) -> String {
    let chars: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(72)
        .collect();
    let lower = chars.to_ascii_lowercase();
    if chars.is_empty() || lower.contains("://") || chars.contains('@') {
        fallback.into()
    } else {
        chars
    }
}

fn version(raw: &str) -> Option<String> {
    let s = raw.trim();
    (!s.is_empty()
        && s.len() <= 24
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'+')))
    .then(|| s.to_owned())
}

fn display_kind(key: &str) -> Option<&'static str> {
    match key.trim().to_ascii_lowercase().as_str() {
        "movie" | "movies" => Some("Movies"),
        "series" | "tv" | "show" => Some("Series"),
        "anime" => Some("Anime"),
        _ => None,
    }
}

fn source_host(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.host_str().map(|host| host.chars().take(96).collect())
}

impl Data {
    pub fn installed_plugins(&self) -> Result<Inventory> {
        self.db.library_sync_state(self.profile).map_err(err)?;
        let key = stored_plugin_state_key(self.plugin_profile);
        let cached = self
            .db
            .get_setting(&key)
            .map_err(|_| "Could not read the selected plugin inventory.")?;
        let state = match cached {
            None => StoredPluginsState::default(),
            Some(raw) if raw.len() <= MAX_NATIVE_PLUGIN_INVENTORY_BYTES => {
                serde_json::from_str::<StoredPluginsState>(&raw)
                    .map_err(|_| "The installed plugin inventory is unreadable.")?
            }
            Some(_) => return Err("The installed plugin inventory is too large to show safely.".into()),
        };
        Ok(project(state, self.profile, self.plugin_profile, &self.db))
    }

    pub fn remove_plugin_repository(&self, key: RepositoryKey) -> Result<Inventory> {
        if self.plugin_profile != self.profile
            || key.owner != self.profile
            || key.account.upgrade().is_none_or(|db| !Arc::ptr_eq(&db, &self.db))
        {
            return Err("Switch to the owning profile to remove this repository.".into());
        }
        if !self
            .db
            .remove_stored_plugin_repository(self.profile, &key.expected)
            .map_err(|_| "Could not remove the saved plugin repository.")?
        {
            return Err("That repository changed. Reopen Plugins and review it again.".into());
        }
        self.installed_plugins()
    }

    pub fn revoke_plugin_consent(&self, change: Revoke) -> Result<Inventory> {
        if self.plugin_profile != self.profile {
            return Err("Switch to the owning profile to revoke fallback plugin permissions.".into());
        }
        let target = match &change {
            Revoke::All => None,
            Revoke::Provider(key)
                if key.owner == self.profile
                    && key.account.upgrade().is_some_and(|db| Arc::ptr_eq(&db, &self.db)) =>
            {
                Some((key.id.as_str(), key.repository.as_str()))
            }
            Revoke::Provider(_) => return Err("That plugin belongs to a different profile.".into()),
        };
        let changed = self
            .db
            .revoke_stored_plugin_consent(self.profile, target)
            .map_err(|_| "The saved fallback permission could not be revoked.")?;
        if !changed {
            return Err("That permission is no longer active. Reopen Plugins to refresh.".into());
        }
        self.installed_plugins()
    }
}

fn project(
    state: StoredPluginsState,
    selected: i32,
    owner: i32,
    db: &Arc<nuvio_storage::Database>,
) -> Inventory {
    let capped = state.repositories.len() > MAX_REPOSITORIES || state.scrapers.len() > MAX_PROVIDERS;
    let mut repos = BTreeMap::new();
    for repo in state.repositories.iter().take(MAX_REPOSITORIES) {
        let Some(host) = source_host(&repo.manifest_url) else {
            continue;
        };
        repos
            .entry(repo.manifest_url.clone())
            .or_insert_with(|| Repository {
                removal: (owner == selected && !capped)
                    .then(|| {
                        nuvio_core::plugins::StoredPluginRemoval::from_state(&state, &repo.manifest_url).map(
                            |expected| RepositoryKey {
                                expected,
                                owner,
                                account: Arc::downgrade(db),
                            },
                        )
                    })
                    .flatten(),
                title: visible_title(&repo.name, "Installed repository"),
                host,
                version: repo.version.as_deref().and_then(version),
                providers: Vec::new(),
            });
    }
    let mut counts = BTreeMap::new();
    for provider in &state.scrapers {
        *counts
            .entry((&provider.repository_url, &provider.id))
            .or_insert(0_u32) += 1;
    }
    for provider in state.scrapers.iter().take(MAX_PROVIDERS) {
        let Some(repo) = repos.get_mut(&provider.repository_url) else {
            continue;
        };
        if provider.id.is_empty()
            || provider.id.len() > 256
            || provider.id.chars().any(|ch| ch.is_control())
            || counts.get(&(&provider.repository_url, &provider.id)) != Some(&1)
        {
            continue;
        }
        repo.providers.push(Provider {
            title: visible_title(&provider.name, "Installed provider"),
            version: version(&provider.version),
            kinds: provider
                .supported_types
                .iter()
                .filter_map(|kind| display_kind(kind))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            in_manifest: provider.manifest_enabled,
            fallback_enabled: provider.enabled && provider.manifest_enabled,
            exposes_settings: provider.has_settings,
            key: ProviderKey {
                id: provider.id.clone(),
                repository: provider.repository_url.clone(),
                owner,
                account: Arc::downgrade(db),
            },
        });
    }
    let mut repositories: Vec<_> = repos.into_values().collect();
    for repo in &mut repositories {
        repo.providers
            .sort_by_key(|provider| provider.title.to_ascii_lowercase());
    }
    repositories.sort_by_key(|repo| repo.title.to_ascii_lowercase());
    Inventory {
        fallback_enabled: state.plugins_enabled,
        group_by_repository: state.group_streams_by_repository,
        inherited: owner != selected,
        repositories,
        capped,
    }
}

#[test]
fn installed_metadata_is_profile_and_account_scoped_and_inheritance_is_read_only() {
    fn seed(db: &nuvio_storage::Database, index: i32, name: &str) {
        let repo = "https://fixture.invalid/repo.json?signed=ignored";
        let raw = serde_json::json!({"repositories":[{"manifestUrl":repo,"name":name}],
            "scrapers":[{"id":"shared_fixture_id","repositoryUrl":repo,"name":name,
                "enabled":true,"manifestEnabled":true,"hasSettings":true}]});
        db.set_setting(&stored_plugin_state_key(index), &raw.to_string())
            .unwrap();
    }
    let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let other = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    seed(&db, 1, "Primary owner");
    seed(&db, 2, "Separate profile");
    seed(&other, 1, "Separate account");
    let primary = Data::new(db.clone(), 1, 1).unwrap();
    let mut second = Data::new(db, 2, 2).unwrap();
    let account = Data::new(other, 1, 1).unwrap();
    let inv = primary.installed_plugins().unwrap();
    assert_eq!(inv.repositories[0].host, "fixture.invalid");
    assert_eq!(
        second.installed_plugins().unwrap().repositories[0].title,
        "Separate profile"
    );
    let provider = inv.repositories[0].providers[0].key.clone();
    assert!(
        account
            .revoke_plugin_consent(Revoke::Provider(provider.clone()))
            .is_err()
    );
    assert!(
        second
            .revoke_plugin_consent(Revoke::Provider(provider.clone()))
            .is_err()
    );
    second.plugin_profile = nuvio_core::plugins::effective_plugin_profile(2, true, true);
    let inherited = second.installed_plugins().unwrap();
    assert!(inherited.inherited);
    assert_eq!(inherited.repositories[0].title, "Primary owner");
    assert!(second.revoke_plugin_consent(Revoke::All).is_err());
    let after = primary.revoke_plugin_consent(Revoke::Provider(provider)).unwrap();
    assert!(!after.repositories[0].providers[0].fallback_enabled);
    assert!(primary.installed_plugins().unwrap().fallback_enabled);
}

#[test]
fn repository_removal_checks_scope_stale_rows_and_preserves_every_other_setting() {
    const TARGET: &str = "https://remove.invalid/manifest.json";
    const KEEP: &str = "https://keep.invalid/manifest.json";
    let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let other_db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let raw = serde_json::json!({
        "pluginsEnabled":true, "groupStreamsByRepository":false,
        "repositories":[{"manifestUrl":TARGET,"name":"Remove","lastUpdated":1},{"manifestUrl":KEEP,"name":"Keep","opaque":2}],
        "scrapers":[{"id":"same","repositoryUrl":TARGET,"enabled":true,"manifestEnabled":true},
                    {"id":"same","repositoryUrl":KEEP,"enabled":true,"manifestEnabled":true,"opaque":3}],
        "future":{"preserve":true}
    });
    let row = stored_plugin_state_key(1);
    let sibling = stored_plugin_state_key(2);
    for (db, key) in [(&db, &row), (&db, &sibling), (&other_db, &row)] {
        db.set_setting(key, &raw.to_string()).unwrap();
    }
    db.set_setting("settings_same", "opaque").unwrap();
    let owner = Data::new(Arc::clone(&db), 1, 1).unwrap();
    let mut guest = Data::new(Arc::clone(&db), 2, 2).unwrap();
    guest.plugin_profile = 1;
    let other = Data::new(Arc::clone(&other_db), 1, 1).unwrap();
    let key = || {
        owner
            .installed_plugins()
            .unwrap()
            .repositories
            .iter()
            .find(|repo| repo.title == "Remove")
            .unwrap()
            .removal
            .clone()
            .unwrap()
    };
    let old = key();
    assert!(
        guest
            .installed_plugins()
            .unwrap()
            .repositories
            .iter()
            .all(|repo| repo.removal.is_none())
    );
    assert!(guest.remove_plugin_repository(old.clone()).is_err());
    assert!(other.remove_plugin_repository(old.clone()).is_err());
    let mut changed = raw.clone();
    changed["repositories"][0]["lastUpdated"] = 2.into();
    db.set_setting(&row, &changed.to_string()).unwrap();
    assert!(owner.remove_plugin_repository(old).is_err());
    let confirmed = key();
    let outcome = owner.remove_plugin_repository(confirmed.clone()).unwrap();
    assert_eq!(outcome.repositories.len(), 1);
    assert_eq!(outcome.repositories[0].title, "Keep");
    assert!(outcome.fallback_enabled && outcome.repositories[0].providers[0].fallback_enabled);
    assert!(owner.remove_plugin_repository(confirmed).is_err());
    changed["repositories"].as_array_mut().unwrap().remove(0);
    changed["scrapers"].as_array_mut().unwrap().remove(0);
    let actual: serde_json::Value = serde_json::from_str(&db.get_setting(&row).unwrap().unwrap()).unwrap();
    assert_eq!(actual, changed);
    assert_eq!(db.get_setting(&sibling).unwrap().unwrap(), raw.to_string());
    assert_eq!(other_db.get_setting(&row).unwrap().unwrap(), raw.to_string());
    assert_eq!(
        db.get_setting("settings_same").unwrap().as_deref(),
        Some("opaque")
    );
}
