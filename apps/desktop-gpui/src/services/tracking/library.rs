//! Changes of the library in use, and of the lists a title is in.
use crate::services::{Data, Result};
use nuvio_core::library::LibraryItem;
use nuvio_gpui_tracking::REMOVAL_CONFIRMATION_REQUIRED;
use nuvio_trackers::tracking::LibrarySourceMode;
pub(crate) use nuvio_gpui_tracking::{
    Lists,
    library_membership::{LibraryListTab, MembershipResolution},
};

#[derive(Clone)]
pub(crate) enum Change {
    Save(Box<LibraryItem>),
    Remove(Box<LibraryItem>),
    SetLists(Box<LibraryItem>, Lists),
}
impl Change {
    pub(crate) fn item(&self) -> &LibraryItem {
        match self {
            Self::Save(item) | Self::Remove(item) | Self::SetLists(item, _) => item,
        }
    }
}

/// What a service did with a change besides following it.
#[derive(Default)]
pub(crate) struct Changed {
    pub(crate) rewrites: Vec<MembershipResolution>,
    /// The status a title new to Nuvio's library starts with.
    pub(crate) status: Option<&'static str>,
    /// Whether the title is in the library now, when it was not like that before.
    pub(crate) saved: Option<bool>,
}

pub(crate) enum Refused {
    /// This service would forget more than the membership, so it has to be asked for.
    Confirm(String),
    Failed(String),
}
impl From<String> for Refused {
    fn from(why: String) -> Self {
        match why.split_once(REMOVAL_CONFIRMATION_REQUIRED) {
            Some((_, service)) => Self::Confirm(service.trim().to_owned()),
            None => Self::Failed(why),
        }
    }
}

impl Data {
    /// Whether a title is in the library in use, wherever that is kept.
    pub(crate) fn is_saved(&self, kind: &str, id: &str) -> Result<bool> {
        self.tracking().is_saved(kind, id)
    }

    /// Whether that is Nuvio's own library.
    pub(crate) fn keeps_library(&self) -> bool {
        self.tracking().library_source() == LibrarySourceMode::Local
    }

    /// `confirmed` names the services that may forget more than the membership.
    pub(crate) async fn change_library(
        &self,
        change: Change,
        confirmed: &[String],
    ) -> std::result::Result<Changed, Refused> {
        let tracking = self.tracking();
        let (kind, id) = (change.item().kind.clone(), change.item().id.clone());
        let before = tracking.is_saved(&kind, &id)?;
        let mut changed = Changed::default();
        match change {
            Change::Save(item) => {
                let saved = tracking.save(*item, confirmed).await?;
                (changed.rewrites, changed.status) = (saved.rewrites, saved.status);
            }
            Change::Remove(item) => tracking.unsave(&item.kind, &item.id, confirmed).await?,
            Change::SetLists(item, lists) => {
                changed.rewrites = tracking.set_lists(&item, &lists, confirmed).await?;
            }
        }
        self.show_saved_posters();
        changed.saved = Some(tracking.is_saved(&kind, &id)?).filter(|after| *after != before);
        Ok(changed)
    }

    /// The titles of the library in use.
    pub(crate) fn library(&self) -> Result<Vec<LibraryItem>> {
        let items = match self.tracking().remote_library() {
            Some(library) => library.items,
            None => self.db.load_library(self.profile).map_err(|e| e.to_string())?,
        };
        self.show_saved_posters();
        Ok(items)
    }
    /// Which posters carry the mark of a saved title.
    pub(crate) fn show_saved_posters(&self) {
        if let Ok(mut membership) = self.poster_membership.write() {
            *membership = self.tracking().saved_keys();
        }
    }
    pub(crate) fn poster_in_library(&self, kind: &str, id: &str) -> bool {
        self.poster_membership.read().is_ok_and(|membership| {
            membership.contains(&format!("{}|{}", kind.to_lowercase(), id.to_lowercase()))
        })
    }
}
