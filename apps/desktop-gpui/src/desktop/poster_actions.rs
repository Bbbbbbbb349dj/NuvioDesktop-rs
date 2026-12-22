//! The actions of a poster anywhere in the app (`PosterActionsHost`).
use super::{zoom_menu::Row, *};
use crate::locale::tr;

impl Player {
    pub(super) fn open_poster_actions(
        &mut self,
        item: MetaPreview,
        source: zoom_menu::Source,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let saved = data
            .db
            .is_in_library(data.profile, &item.kind, &item.id)
            .unwrap_or_default();
        let watched = data.poster_watched(&item.kind, &item.id);
        let subtitle = match item
            .release_info
            .as_deref()
            .map(str::trim)
            .filter(|raw| !raw.is_empty())
        {
            Some(raw) => crate::locale_format::release_date(cx, raw),
            None => {
                let mut letters = item.kind.chars();
                letters
                    .next()
                    .map(|first| first.to_uppercase().chain(letters).collect())
                    .unwrap_or_default()
            }
        };
        let (kept, seen) = (item.clone(), item.clone());
        let library = if saved {
            Row::new(
                "material:deleteOutline",
                tr(cx, "hero_remove_from_library", "Remove from library"),
                move |v, cx| v.save_poster(kept.clone(), false, cx),
            )
            .burning()
        } else {
            Row::new(
                "material:add",
                tr(cx, "hero_add_to_library", "Add to library"),
                move |v, cx| v.save_poster(kept.clone(), true, cx),
            )
        };
        let history = if watched {
            (
                "material:checkCircle",
                tr(cx, "hero_mark_unwatched", "Mark as unwatched"),
            )
        } else {
            (
                "material:checkCircleOutline",
                tr(cx, "hero_mark_watched", "Mark as watched"),
            )
        };
        let rows = vec![
            library,
            Row::new(history.0, history.1, move |v, cx| {
                v.watch_poster(seen.clone(), cx)
            }),
        ];
        self.open_zoom_menu(source, item.name, subtitle, rows, cx);
    }

    fn save_poster(&mut self, item: MetaPreview, saved: bool, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let work = rt().spawn_blocking(move || {
            data.set_poster_saved(&item, saved)?;
            Ok::<_, String>((data, item))
        });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |v, cx| {
                let message = match done {
                    Ok(Ok((data, item))) => {
                        let a = v.app();
                        if let Some(event) = a
                            .library_events
                            .prepare_for_explicit_save(&data, &item.kind, &item.id, saved)
                        {
                            drop(rt().spawn(event.deliver()));
                        }
                        if saved {
                            tr(cx, "library_added_toast", "Added to library").to_owned()
                        } else {
                            tr(cx, "library_removed_toast", "Removed from library").to_owned()
                        }
                    }
                    Ok(Err(error)) => error,
                    Err(_) => "The operation was interrupted. Try again.".into(),
                };
                v.app().notify(message);
                v.poster_changed(cx);
            });
        })
        .detach();
    }

    fn watch_poster(&mut self, item: MetaPreview, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let work = rt().spawn(async move { data.toggle_poster_watched(&item).await });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |v, cx| {
                match done {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => v.app().notify(error),
                    Err(_) => v.app().notify("The operation was interrupted. Try again.".into()),
                }
                v.poster_changed(cx);
            });
        })
        .detach();
    }

    /// The page on screen may list what the action changed.
    fn poster_changed(&mut self, cx: &mut Context<Self>) {
        match self.app().page {
            Page::Section(Section::Home) => self.refresh_home(false, cx),
            Page::Section(Section::Library) => self.section(Section::Library, cx),
            _ => cx.notify(),
        }
    }
}
