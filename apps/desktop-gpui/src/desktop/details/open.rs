//! Opening a title and the two actions of its page that write to the profile.
use crate::desktop::*;

impl Player {
    pub(in crate::desktop) fn open_details(&mut self, kind: String, id: String, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        if kind == "collection"
            && let Some(collection) = d.server_collection(&id, &a.title_on_home(&id))
        {
            self.job(
                async move { d.page(collection, "", None, 0).await },
                cx,
                |v, rail, cx| {
                    v.open_catalog(rail, cx);
                },
            );
            return;
        }
        let saved_owner = if let Page::LibraryExtras(library::Screen::SavedSection(s)) = &a.page {
            let Some(owner) = s.card_owner(a, &kind, &id) else {
                a.notice = Some("This title is no longer in this Saved section.".into());
                cx.notify();
                return;
            };
            if let Page::LibraryExtras(library::Screen::SavedSection(s)) = &mut a.page {
                s.note_activation(&kind, &id);
            }
            Some(owner)
        } else {
            None
        };
        let folder_owner = match &a.page {
            Page::LibraryExtras(library::Screen::Folder(folder)) if id.starts_with("tmdb:") => {
                folder.tmdb_card_owner(&kind, &id)
            }
            _ => None,
        };
        self.job(
            async move {
                if let Some(owner) = &folder_owner {
                    owner.check_card(&d)?;
                }
                if let Some(owner) = &saved_owner {
                    owner.check_card(&d, &kind, &id)?;
                }
                let m = d.meta(&kind, &id).await?;
                if let Some(owner) = &saved_owner {
                    owner.check_card(&d, &kind, &id)?;
                }
                if let Some(owner) = &folder_owner {
                    owner.check_card(&d)?;
                }
                let sv =
                    d.db.is_in_library(d.profile, &m.kind, &m.id)
                        .map_err(|e| e.to_string())?;
                let detail = d.details_state(&m)?;
                Ok((m, sv, detail))
            },
            cx,
            |v, (m, sv, detail), _| {
                let a = v.app();
                a.season = series::initial_season(&m, detail.target.as_deref());
                a.series_ui = Default::default();
                a.series_ui.reveal_target.set(true);
                a.saved = sv;
                a.details = detail;
                a.description_expanded = false;
                a.details_menu = false;
                a.navigate(Page::Details(Arc::new(m)), true);
            },
        )
    }

    pub(in crate::desktop) fn set_title_watched(&mut self, m: Arc<MetaDetails>, episode: Option<String>, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                let ep = if let Some(id) = episode.as_deref() {
                    Some(
                        m.videos
                            .iter()
                            .find(|e| e.id == id)
                            .ok_or("Episode unavailable.")?,
                    )
                } else {
                    None
                };
                d.toggle_title_watched(&m, ep)
            },
            cx,
            |v, state, _| v.app().details = state,
        )
    }

    pub(in crate::desktop) fn toggle_saved(&mut self, m: Arc<MetaDetails>, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                let saved = d.toggle_save(&m)?;
                Ok((d, m, saved))
            },
            cx,
            |v, (d, m, saved), _| {
                let a = v.app();
                a.saved = saved;
                if let Some(event) = a
                    .library_events
                    .prepare_for_explicit_save(&d, &m.kind, &m.id, saved)
                {
                    drop(rt().spawn(event.deliver()));
                }
            },
        )
    }
}
