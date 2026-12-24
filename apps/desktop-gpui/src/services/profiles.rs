//! What the profiles of the account can look like: the avatars (`AvatarRepository`) and, when the
//! membership has them, the backgrounds of the profile picker (`ProfileBackgroundRepository`).
use super::{Result, err};
use nuvio_core::paths::HostOs;
use nuvio_net::{HttpClient, ImageCache, NetConfig, target_guard::LocalTargetGuard};
use nuvio_sync::{
    Accounts, NuvioProfile,
    membership::{CosmeticEntitlement, MemberAccess},
    normalized_avatar_url,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

/// `VerificationIntervalMs`.
const VERIFIED_FOR: Duration = Duration::from_secs(15 * 60);
const PICTURES: u64 = 64 * 1024 * 1024;

/// The pictures for members are not public: they are kept as files.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Picture {
    Link(String),
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) id: String,
    pub(crate) name: String,
    /// The colour behind an avatar.
    pub(crate) color: Option<String>,
    pub(crate) picture: Option<Picture>,
}

#[derive(Clone, Default)]
pub(crate) struct Looks {
    pub(crate) avatars: Vec<Look>,
    /// `None` when the membership does not have them.
    pub(crate) backgrounds: Option<Vec<Look>>,
    /// What the account is called for its membership.
    pub(crate) tier: Option<nuvio_sync::membership::MemberTier>,
    /// Pictures that need no profile to be open.
    pub(crate) images: Option<ImageCache>,
}

impl Looks {
    pub(crate) fn avatar(&self, id: Option<&str>) -> Option<&Look> {
        let id = id?;
        self.avatars.iter().find(|avatar| avatar.id == id)
    }
    /// `profileAvatarImageUrl`: the profile's own picture goes before the catalog's.
    pub(crate) fn picture(&self, profile: &NuvioProfile) -> Option<Picture> {
        let own = normalized_avatar_url(profile.avatar_url.as_deref()).map(Picture::Link);
        own.or_else(|| self.avatar(profile.avatar_id.as_deref())?.picture.clone())
    }
    /// `resolveProfileBackground`.
    pub(crate) fn background(&self, profile: &NuvioProfile) -> Option<Picture> {
        let backgrounds = self.backgrounds.as_ref()?;
        let named = |value: &Option<String>| {
            let value = value.as_deref().map(str::trim);
            value.filter(|value| !value.is_empty()).map(str::to_owned)
        };
        if let Some(own) = named(&profile.profile_background_url) {
            return Some(Picture::Link(own));
        }
        let id = named(&profile.profile_background_id)?;
        backgrounds.iter().find(|look| look.id == id)?.picture.clone()
    }

    /// The avatars that everybody has.
    pub(crate) async fn everybody(accounts: &Accounts) -> Result<Self> {
        let avatars = accounts.avatars(false).await.map_err(err)?;
        let avatars: Vec<Look> = avatars
            .into_iter()
            .map(|avatar| Look {
                id: avatar.id,
                name: avatar.display_name,
                color: avatar.bg_color,
                picture: avatar.image_url.map(Picture::Link),
            })
            .collect();
        Ok(Self {
            images: images(&avatars).ok(),
            avatars,
            backgrounds: None,
            tier: None,
        })
    }

    /// Adds what the membership has. Whatever cannot be read now is left out.
    pub(crate) async fn with_membership(mut self, accounts: &Accounts) -> Self {
        let Some(access) = access(accounts, false).await else {
            return self;
        };
        self.tier = access.tier;
        let Ok(folder) = folder() else { return self };
        if access.includes(CosmeticEntitlement::ProfileAvatars)
            && let Ok(mut items) = accounts.get_member_profile_avatar_catalog().await
        {
            items.sort_by(|a, b| (&a.category, a.sort_order).cmp(&(&b.category, b.sort_order)));
            for item in items {
                let asset = Asset {
                    bucket: "membership-profile-avatars",
                    path: &item.storage_path,
                    id: &item.id,
                    version: item.asset_version,
                };
                if let Some(picture) = asset.fetch(accounts, &folder).await {
                    self.avatars.push(Look {
                        id: item.id,
                        name: item.display_name,
                        color: item.bg_color,
                        picture: Some(picture),
                    });
                }
            }
        }
        if access.includes(CosmeticEntitlement::ProfileBackgrounds) {
            let items = accounts.get_profile_background_catalog().await;
            let items = items.unwrap_or_default().into_iter().map(async |item| {
                let asset = Asset {
                    bucket: "membership-profile-backgrounds",
                    path: &item.storage_path,
                    id: &item.id,
                    version: item.asset_version,
                };
                let picture = asset.fetch(accounts, &folder).await;
                Look {
                    id: item.id,
                    name: item.display_name,
                    color: None,
                    picture,
                }
            });
            self.backgrounds = Some(futures::future::join_all(items).await);
        }
        self
    }
}

struct Asset<'a> {
    bucket: &'a str,
    path: &'a str,
    id: &'a str,
    version: i32,
}
impl Asset<'_> {
    async fn fetch(&self, accounts: &Accounts, folder: &Path) -> Option<Picture> {
        let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        let id: String = self.id.chars().map(|c| if known(c) { c } else { '_' }).collect();
        let folder = folder.join(self.bucket);
        let file = folder.join(format!("{id}-v{}.png", self.version));
        if file.metadata().is_ok_and(|file| file.len() > 0) {
            return Some(Picture::File(file));
        }
        let bytes = accounts
            .download_member_asset(self.bucket, self.path)
            .await
            .ok()?;
        let part = file.with_extension("part");
        std::fs::create_dir_all(&folder).ok()?;
        std::fs::write(&part, bytes).ok()?;
        std::fs::rename(&part, &file).ok()?;
        Some(Picture::File(file))
    }
}

fn folder() -> Result<PathBuf> {
    let cache = dirs::cache_dir().ok_or("Cannot locate the application cache.")?;
    Ok(super::app_dir(&cache, HostOs::current()).join("membership"))
}

fn images(avatars: &[Look]) -> Result<ImageCache> {
    let cache = dirs::cache_dir().ok_or("Cannot locate the application cache.")?;
    let folder = super::app_dir(&cache, HostOs::current()).join("images/profiles");
    // The account's own server may be on this network, and its avatars with it.
    let own = avatars.iter().find_map(|avatar| match &avatar.picture {
        Some(Picture::Link(link)) => Some(link.clone()),
        _ => None,
    });
    let guard = LocalTargetGuard::with_source(Arc::new(move || own.clone().into_iter().collect()));
    let client = HttpClient::new(NetConfig::default()).map_err(err)?;
    let cache = ImageCache::new(client, folder, PICTURES).map_err(err)?;
    cache.with_local_target_guard(guard).map_err(err)
}

/// What the membership of the account has (`MemberAccessRepository`), asked again only when the
/// last answer is old. Without an answer nothing is promised.
pub(super) async fn access(accounts: &Accounts, again: bool) -> Option<MemberAccess> {
    static LAST: Mutex<Option<(String, Instant, MemberAccess)>> = Mutex::new(None);
    let user = accounts.current_user().await.filter(|user| !user.is_anonymous)?;
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some((id, at, access)) = last
        && !again
        && id == user.id
        && at.elapsed() < VERIFIED_FOR
    {
        return Some(access);
    }
    let asked = accounts.as_user(&user, accounts.get_member_access());
    let access = asked.await.ok()?;
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    *last = Some((user.id, Instant::now(), access.clone()));
    Some(access)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(id: &str) -> Look {
        Look {
            id: id.into(),
            name: id.into(),
            color: None,
            picture: Some(Picture::File(id.into())),
        }
    }

    #[test]
    fn a_profile_shows_its_own_picture_before_the_catalogs() {
        let looks = Looks {
            avatars: vec![look("one")],
            ..Looks::default()
        };
        let mut profile = NuvioProfile {
            avatar_id: Some("one".into()),
            ..NuvioProfile::default()
        };
        assert_eq!(looks.picture(&profile), look("one").picture);
        profile.avatar_url = Some("not a link".into());
        assert_eq!(looks.picture(&profile), look("one").picture);
        profile.avatar_url = Some("https://a.invalid/me.png".into());
        let own = Picture::Link("https://a.invalid/me.png".into());
        assert_eq!(looks.picture(&profile), Some(own));
        profile = NuvioProfile::default();
        profile.avatar_id = Some("gone".into());
        assert_eq!(looks.picture(&profile), None);
    }

    #[test]
    fn a_background_needs_the_membership() {
        let mut looks = Looks::default();
        let mut profile = NuvioProfile {
            profile_background_id: Some("sea".into()),
            ..NuvioProfile::default()
        };
        assert_eq!(looks.background(&profile), None);
        looks.backgrounds = Some(vec![look("sea")]);
        assert_eq!(looks.background(&profile), look("sea").picture);
        profile.profile_background_url = Some(" https://a.invalid/b.png ".into());
        let own = Picture::Link("https://a.invalid/b.png".into());
        assert_eq!(looks.background(&profile), Some(own));
    }
}
