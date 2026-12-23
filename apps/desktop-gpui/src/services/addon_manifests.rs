//! Reads the manifests of installed addons again (`AddonRepository.refreshAddon`).
use super::{Data, Result, sync::Pulled, tracking::Event};
use futures::{StreamExt, stream::FuturesUnordered};
use nuvio_addons::AddonClient;
use nuvio_storage::Database;
use std::{future::Future, sync::Arc};

/// Why an addon that did not follow the user keeps its old manifest.
const ASKS: &str = "This addon now asks to follow what you watch. Remove it and add it again to agree.";

/// Returns whether the stored manifest is another one now. An addon that is gone stays gone.
async fn read(db: &Database, client: &AddonClient, owner: i32, address: &str, force: bool) -> Result<bool> {
    let manifest = client.reload_manifest(address, force).await;
    let manifest = manifest.map_err(|error| error.to_string())?;
    let stored = db.update_addons(owner, |addons| {
        let Some(addon) = addons.iter_mut().find(|addon| addon.manifest_url == address) else {
            return Ok(false);
        };
        // One that did not follow the user must not start to without being agreed to. One that the
        // account or another app brought was agreed to there, and is told nothing here until it is
        // added here (`library_events.rs`).
        let agreed = |before: &nuvio_core::addons::AddonManifest| {
            !manifest.is_tracking_addon() || before.is_tracking_addon() && before.id == manifest.id
        };
        if !addon.manifest.as_ref().is_none_or(agreed) {
            return Err(ASKS.to_owned());
        }
        let changed = addon.manifest.as_ref() != Some(&manifest);
        addon.manifest = Some(manifest);
        Ok(changed)
    });
    stored.map_err(|error| error.to_string())?
}

impl Data {
    /// The Refresh button of an addon.
    pub(crate) async fn refresh_addon(&self, address: &str) -> Result<()> {
        let done = read(&self.db, &self.client, self.addon_profile, address, true).await;
        done.map(|_| ())
    }

    /// Reads these manifests together. Each one that changed is told to the screens as it arrives, so
    /// a slow addon does not hold back the others. The profile can be left meanwhile.
    pub(crate) fn read_manifests(
        &self,
        addresses: Vec<String>,
    ) -> impl Future<Output = ()> + Send + 'static + use<> {
        let (db, client, owner) = (self.db.clone(), self.client.clone(), self.addon_profile);
        let screens = Arc::downgrade(&self.tracking);
        async move {
            let ask = |address: &String| {
                let (db, client, address) = (&db, &client, address.clone());
                async move { read(db, client, owner, &address, false).await }
            };
            let mut asked: FuturesUnordered<_> = addresses.iter().map(ask).collect();
            while let Some(done) = asked.next().await {
                match (done, screens.upgrade()) {
                    (_, None) => return,
                    (Ok(true), Some(screens)) => screens.tell(Event::Changed(Pulled {
                        addons: true,
                        ..Pulled::default()
                    })),
                    (Ok(false), _) => {}
                    // The reason can name the address, and that can hold a key.
                    (Err(_), _) => log::warn!("the manifest of an addon could not be read"),
                }
            }
        }
    }

    /// `AddonRepository.initialize`: what the addons in use can do now. Until each answers, its
    /// stored manifest stays in use.
    pub(crate) fn read_all_manifests(&self) -> impl Future<Output = ()> + Send + 'static + use<> {
        let addons = self.addon_list().unwrap_or_default().into_iter();
        let addresses = addons
            .filter(|addon| addon.enabled)
            .map(|addon| addon.manifest_url);
        self.read_manifests(addresses.collect())
    }
}
