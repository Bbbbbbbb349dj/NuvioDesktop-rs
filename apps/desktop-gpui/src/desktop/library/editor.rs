use super::super::{Field, view::input};
use super::*;
use crate::services::library::editor::{CatalogChoice, CollectionChange};
use nuvio_core::collections::CollectionSource;

#[path = "editor_layout.rs"]
mod layout;

#[derive(Clone)]
pub(in crate::desktop) enum Place {
    List,
    Collection(String),
    Folder(String, String),
}
#[derive(Clone)]
pub(in crate::desktop) enum TextEdit {
    CollectionName(String),
    FolderName(String, String),
    Cover(String, String),
    Emoji(String, String),
    Backdrop(String),
}
impl TextEdit {
    fn label(&self) -> &'static str {
        match self {
            Self::Cover(..) => "Cover image URL",
            Self::Emoji(..) => "Cover emoji",
            Self::Backdrop(..) => "Backdrop image URL",
            Self::CollectionName(..) => "Collection name",
            _ => "Folder name",
        }
    }
    fn change(self, value: String) -> (CollectionChange, Place) {
        use TextEdit::*;
        let optional = |s: String| (!s.trim().is_empty()).then_some(s);
        match self {
            CollectionName(c) => (
                CollectionChange::RenameCollection(c.clone(), value),
                Place::Collection(c),
            ),
            FolderName(c, f) => (
                CollectionChange::RenameFolder(c.clone(), f.clone(), value),
                Place::Folder(c, f),
            ),
            Cover(c, f) => (
                CollectionChange::Cover(c.clone(), f.clone(), optional(value)),
                Place::Folder(c, f),
            ),
            Emoji(c, f) => (
                CollectionChange::Emoji(c.clone(), f.clone(), optional(value)),
                Place::Folder(c, f),
            ),
            Backdrop(c) => (
                CollectionChange::Backdrop(c.clone(), optional(value)),
                Place::Collection(c),
            ),
        }
    }
}
#[derive(Clone)]
pub(in crate::desktop) enum Editor {
    List(Arc<Vec<Collection>>),
    Collection(Arc<Collection>),
    Folder(String, Arc<CollectionFolder>),
    Text(TextEdit),
    Catalogs(String, String, Arc<Vec<CatalogChoice>>),
    Genres(String, String, Arc<CatalogChoice>),
    Import(Arc<crate::services::library::archive::Archive>),
    Cloud(crate::services::library::archive::CloudAction),
    Confirm {
        title: String,
        details: &'static str,
        change: Arc<CollectionChange>,
        to: Place,
        unwind: usize,
    },
}

pub(in crate::desktop) struct DraftSession {
    root: crate::services::library::editor::CollectionDraft,
    folder_checkpoint: Option<crate::services::library::editor::CollectionDraft>,
}

impl DraftSession {
    pub(super) fn is_new_collection(&self, id: &str) -> bool {
        self.root.root_id() == id && self.root.is_new()
    }

    pub(super) fn is_new_folder(&self, parent: &str, id: &str) -> bool {
        self.root.root_id() == parent
            && self.folder_checkpoint.as_ref().is_some_and(|checkpoint| {
                !checkpoint
                    .list()
                    .iter()
                    .any(|c| c.id == parent && c.folders.iter().any(|f| f.id == id))
            })
    }
}

fn refresh_draft_routes(back: &mut [Page], draft: &Arc<Vec<Collection>>) {
    for old in back {
        let Page::LibraryExtras(super::Screen::Editor(edit)) = old else {
            continue;
        };
        let place = match edit {
            Editor::Collection(c) => Place::Collection(c.id.clone()),
            Editor::Folder(c, f) => Place::Folder(c.clone(), f.id.clone()),
            _ => continue,
        };
        if let Some(new) = for_place(draft.clone(), place) {
            *edit = new;
        }
    }
}

pub(super) fn view(e: &Editor, a: &Desktop, cx: &Context<Player>) -> Div {
    match e {
        Editor::Import(archive) => super::editor_archive::import_confirmation(archive, cx),
        Editor::Cloud(action) => super::editor_archive::cloud_confirmation(*action, cx),
        Editor::List(list) => {
            let mut view = col()
                .child(heading("Manage collections"))
                .child(muted(
                    "Edit a collection and choose Save to apply it to this profile.",
                ))
                .child({
                    let control = button(
                        "collection-create",
                        "New collection",
                        cx,
                        Player::editor_new_collection,
                    );
                    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                    let control = test_probe(control, "New collection");
                    control
                });
            view = view.child(super::editor_archive::actions(a, cx));
            for (i, c) in list.iter().enumerate() {
                let key = c.id.clone();
                let mut line = row().flex_wrap().child(button(
                    ("collection-manage", i),
                    format!("Edit {}", c.title),
                    cx,
                    move |v, cx| v.editor_open(Place::Collection(key.clone()), cx),
                ));
                if i > 0 {
                    let key = c.id.clone();
                    line = line.child(button(("collection-up", i), "Move up", cx, move |v, cx| {
                        v.collection_change(
                            CollectionChange::MoveCollection(key.clone(), true),
                            Place::List,
                            0,
                            cx,
                        )
                    }));
                }
                if i + 1 < list.len() {
                    let key = c.id.clone();
                    line = line.child(button(("collection-down", i), "Move down", cx, move |v, cx| {
                        v.collection_change(
                            CollectionChange::MoveCollection(key.clone(), false),
                            Place::List,
                            0,
                            cx,
                        )
                    }));
                }
                let delete_id = c.id.clone();
                line = line.child(button(("delete-collection", i), "Delete…", cx, move |v, cx| {
                    v.confirm_collection(
                        "Delete collection?".into(),
                        "This removes the collection and its folders, not media or addons.",
                        CollectionChange::DeleteCollection(delete_id.clone()),
                        Place::List,
                        1,
                        cx,
                    );
                }));
                view = view.child(line);
            }
            view
        }
        Editor::Collection(c) => layout::collection(c, a, cx),
        Editor::Folder(c, f) => layout::folder(c, f, a, cx),
        Editor::Text(text) => col()
            .child(heading(text.label()))
            .child(input(Field::Name, "collection-editor-field", text.label(), a, cx))
            .child(
                row()
                    .child(button(
                        "collection-save",
                        "Apply",
                        cx,
                        Player::save_collection_text,
                    ))
                    .child(button("collection-cancel", "Cancel", cx, |v, cx| {
                        v.back_screen(cx)
                    })),
            ),
        Editor::Catalogs(c, f, list) => {
            let mut view = col().child(heading("Choose an addon catalog"));
            if list.is_empty() && !a.loading {
                view = view.child(muted("No enabled addon has a supported catalog."));
            }
            for (i, s) in list.iter().enumerate() {
                let (c, f, s) = (c.clone(), f.clone(), Arc::new(s.clone()));
                view = view.child(button(("folder-catalog", i), s.label(), cx, move |v, cx| {
                    v.show_editor(Editor::Genres(c.clone(), f.clone(), s.clone()), true, cx)
                }));
            }
            view
        }
        Editor::Genres(c, f, choice) => {
            let mut view = col().child(heading(choice.label())).child("Choose a genre");
            let choices = (!choice.requires_genre)
                .then_some(None)
                .into_iter()
                .chain(choice.genres.iter().cloned().map(Some));
            for (i, genre) in choices.enumerate() {
                let (c, f, s) = (c.clone(), f.clone(), choice.as_ref().clone());
                let label = genre.clone().unwrap_or_else(|| "All genres".into());
                view = view.child(button(("folder-genre", i), label, cx, move |v, cx| {
                    v.collection_change(
                        CollectionChange::AddSource(c.clone(), f.clone(), s.clone(), genre.clone()),
                        Place::Folder(c.clone(), f.clone()),
                        2,
                        cx,
                    )
                }));
            }
            view
        }
        Editor::Confirm {
            title,
            details,
            change,
            to,
            unwind,
        } => {
            let (change, to, unwind) = (change.clone(), to.clone(), *unwind);
            col().child(heading(title.clone())).child(*details).child(
                row()
                    .child(button("collection-confirm-cancel", "Cancel", cx, |v, cx| {
                        v.back_screen(cx)
                    }))
                    .child(button("collection-confirm-delete", "Delete", cx, move |v, cx| {
                        v.collection_change(change.as_ref().clone(), to.clone(), unwind, cx)
                    })),
            )
        }
    }
}

fn describe_source(s: &CollectionSource, index: usize) -> String {
    if let Some(addon) = s.addon_catalog_source() {
        let genre = addon.genre.map_or_else(String::new, |g| format!(" · {g}"));
        return format!("{} · {}{}", addon.addon_id, addon.catalog_id, genre);
    }
    s.title
        .clone()
        .unwrap_or_else(|| format!("{} source {}", s.provider, index + 1))
}

fn for_place(list: Arc<Vec<Collection>>, place: Place) -> Option<Editor> {
    match place {
        Place::List => Some(Editor::List(list)),
        Place::Collection(id) => list
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .map(Arc::new)
            .map(Editor::Collection),
        Place::Folder(c, id) => list
            .iter()
            .find(|col| col.id == c)?
            .folders
            .iter()
            .find(|f| f.id == id)
            .cloned()
            .map(Arc::new)
            .map(|f| Editor::Folder(c, f)),
    }
}

pub(super) fn refresh_return_routes(back: &mut [Page], list: &Arc<Vec<Collection>>) {
    for old in back {
        let Page::LibraryExtras(screen) = old else {
            continue;
        };
        match screen {
            super::Screen::Collections(collections) => *collections = list.clone(),
            super::Screen::Collection(c) => {
                if let Some(item) = list.iter().find(|item| item.id == c.id) {
                    *c = Arc::new(item.clone())
                }
            }
            super::Screen::Editor(edit) => {
                let place = match edit {
                    Editor::List(_) => Place::List,
                    Editor::Collection(c) => Place::Collection(c.id.clone()),
                    Editor::Folder(c, f) => Place::Folder(c.clone(), f.id.clone()),
                    _ => continue,
                };
                *edit = for_place(list.clone(), place).unwrap_or_else(|| Editor::List(list.clone()));
            }
            _ => {}
        }
    }
}

impl Player {
    pub(super) fn show_editor(&mut self, e: Editor, push: bool, cx: &mut Context<Self>) {
        self.app()
            .navigate(Page::LibraryExtras(super::Screen::Editor(e)), push);
        cx.notify();
    }
    pub(in crate::desktop) fn collection_draft_before_back(&mut self) {
        let a = self.app();
        let Page::LibraryExtras(super::Screen::Editor(editor)) = &a.page else {
            return;
        };
        match editor {
            Editor::Collection(_) => a.collection_draft = None,
            Editor::Folder(..) => {
                if let Some(session) = a.collection_draft.as_mut()
                    && let Some(root) = session.folder_checkpoint.take()
                {
                    session.root = root;
                    let list = Arc::new(session.root.list().to_vec());
                    refresh_draft_routes(&mut a.back, &list);
                }
            }
            _ => {}
        }
    }

    fn editor_new_collection(&mut self, cx: &mut Context<Self>) {
        self.editor_begin_draft(None, cx)
    }

    fn editor_begin_draft(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { data.begin_collection_draft(id.as_deref()) },
            cx,
            |v, root, cx| {
                let view = for_place(
                    Arc::new(root.list().to_vec()),
                    Place::Collection(root.root_id().to_owned()),
                );
                if let Some(view) = view {
                    v.app().collection_draft = Some(DraftSession {
                        root,
                        folder_checkpoint: None,
                    });
                    v.show_editor(view, true, cx);
                }
            },
        );
    }

    pub(in crate::desktop) fn editor_open(&mut self, place: Place, cx: &mut Context<Self>) {
        match place {
            Place::Collection(id) => self.editor_begin_draft(Some(id), cx),
            Place::Folder(parent, folder) => {
                let Some(session) = self.app().collection_draft.as_mut() else {
                    return;
                };
                if session.root.root_id() != parent {
                    return;
                }
                let view = for_place(
                    Arc::new(session.root.list().to_vec()),
                    Place::Folder(parent, folder),
                );
                if let Some(view) = view {
                    session.folder_checkpoint = Some(session.root.clone());
                    self.show_editor(view, true, cx);
                }
            }
            Place::List => {
                let a = self.app();
                a.collection_draft = None;
                let Some(data) = a.data.clone() else { return };
                self.job(async move { data.collections() }, cx, |v, list, cx| {
                    v.show_editor(Editor::List(Arc::new(list)), true, cx);
                });
            }
        }
    }

    fn editor_add_folder_draft(&mut self, id: String, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let Some(session) = a.collection_draft.as_mut() else {
            return;
        };
        let checkpoint = session.root.clone();
        let title = crate::locale::tr(cx, "collections_editor_new_folder", "New Folder");
        if let Err(reason) = data.change_collection_draft(
            &mut session.root,
            CollectionChange::NewFolder(id.clone(), title.into()),
        ) {
            a.notice = Some(reason);
            cx.notify();
            return;
        }
        let Some(folder) = session
            .root
            .list()
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| c.folders.last())
        else {
            return;
        };
        let view = Editor::Folder(id, Arc::new(folder.clone()));
        session.folder_checkpoint = Some(checkpoint);
        self.show_editor(view, true, cx);
    }

    fn save_editor_draft(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading {
            return;
        }
        let Some(session) = a.collection_draft.as_mut() else {
            return;
        };
        if matches!(
            a.page,
            Page::LibraryExtras(super::Screen::Editor(Editor::Folder(..)))
        ) {
            session.folder_checkpoint = None;
            let list = Arc::new(session.root.list().to_vec());
            refresh_draft_routes(&mut a.back, &list);
            self.back_screen(cx);
            return;
        }
        if !matches!(
            a.page,
            Page::LibraryExtras(super::Screen::Editor(Editor::Collection(_)))
        ) {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let snapshot = session.root.clone();
        self.job(
            async move { data.save_collection_draft(&snapshot) },
            cx,
            |v, list, cx| {
                let a = v.app();
                a.collection_draft = None;
                a.home_collections = list.clone();
                let list = Arc::new(list);
                refresh_return_routes(&mut a.back, &list);
                if matches!(
                    a.back.last(),
                    Some(Page::LibraryExtras(super::Screen::Editor(Editor::List(_))))
                ) {
                    v.back_screen(cx);
                } else {
                    v.show_editor(Editor::List(list), false, cx);
                }
                v.app().notice = Some("Saved on this device.".into());
                cx.notify();
            },
        );
    }

    fn editor_catalogs(&mut self, c: String, f: String, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.show_editor(Editor::Catalogs(c.clone(), f.clone(), Arc::default()), true, cx);
        self.job(async move { d.collection_choices() }, cx, move |v, list, cx| {
            v.show_editor(Editor::Catalogs(c, f, Arc::new(list)), false, cx)
        });
    }
    fn begin_collection_text(&mut self, text: TextEdit, value: String, cx: &mut Context<Self>) {
        self.show_editor(Editor::Text(text), true, cx);
        let a = self.app();
        a.fields.name = value;
        a.fields.focus_on(Field::Name);
        cx.notify();
    }
    pub(in crate::desktop) fn editing_collection_text(&mut self) -> bool {
        matches!(
            self.app().page,
            Page::LibraryExtras(super::Screen::Editor(Editor::Text(_)))
        )
    }
    pub(in crate::desktop) fn save_collection_text(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Page::LibraryExtras(super::Screen::Editor(Editor::Text(ref draft))) = a.page else {
            return;
        };
        let (change, to) = draft.clone().change(a.fields.name.clone());
        self.collection_change(change, to, 1, cx);
    }
    #[allow(clippy::too_many_arguments)]
    fn confirm_collection(
        &mut self,
        title: String,
        details: &'static str,
        change: CollectionChange,
        to: Place,
        unwind: usize,
        cx: &mut Context<Self>,
    ) {
        self.show_editor(
            Editor::Confirm {
                title,
                details,
                change: Arc::new(change),
                to,
                unwind,
            },
            true,
            cx,
        )
    }
    fn collection_change(
        &mut self,
        change: CollectionChange,
        to: Place,
        unwind: usize,
        cx: &mut Context<Self>,
    ) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        let a = self.app();
        if let Some(session) = a.collection_draft.as_mut() {
            let removed_folder = matches!(change, CollectionChange::DeleteFolder(..));
            if let Err(reason) = d.change_collection_draft(&mut session.root, change) {
                a.notice = Some(reason);
                cx.notify();
                return;
            }
            if removed_folder {
                session.folder_checkpoint = None;
            }
            let list = Arc::new(session.root.list().to_vec());
            a.back.truncate(a.back.len().saturating_sub(unwind));
            refresh_draft_routes(&mut a.back, &list);
            if let Some(next) = for_place(list, to) {
                self.show_editor(next, false, cx);
            }
            return;
        }
        self.job(
            async move { d.edit_collections(change) },
            cx,
            move |v, list, cx| {
                let list = Arc::new(list);
                v.app().home_collections = list.as_ref().clone();
                let back = &mut v.app().back;
                back.truncate(back.len().saturating_sub(unwind));
                refresh_return_routes(back, &list);
                v.show_editor(
                    for_place(list.clone(), to).unwrap_or(Editor::List(list)),
                    false,
                    cx,
                );
                v.app().notice = Some("Saved on this device.".into());
            },
        );
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static EDITOR_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<String, gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
fn test_probe(control: gpui::Stateful<Div>, label: &str) -> gpui::Stateful<Div> {
    let label = label.to_owned();
    control.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                EDITOR_BOUNDS.with_borrow_mut(|seen| {
                    seen.insert(label.clone(), bounds);
                });
            },
        )
        .absolute()
        .inset_0(),
    )
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod tests {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, px, size};
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };

    fn act<R>(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        call: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(win.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, call)
        })
        .unwrap()
    }
    fn await_view(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        predicate: impl Fn(&mut Player) -> bool,
    ) {
        let start = Instant::now();
        loop {
            app.run_until_parked();
            if act(app, win, |p, _| predicate(p)) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "No collection editor state change"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and headless rendering"]
    fn real_desktop_collection_editor() {
        let base =
            PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use tools/verify-desktop.sh"));
        let root = base.join(format!("isolated-editor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let dbdir = root.clone();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(860.)), |w, cx| {
                cx.new(|cx| {
                    let mut p = Player::new(w, cx);
                    p.start_host(move || crate::services::Host::configured(&dbdir, "", ""), cx);
                    p
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        await_view(&mut app, win, |p| {
            p.desktop.as_ref().is_some_and(|a| a.data.is_some() && !a.loading)
        });
        act(&mut app, win, |p, cx| p.editor_open(Place::List, cx));
        await_view(&mut app, win, |p| {
            matches!(
                &p.app().page,
                Page::LibraryExtras(super::super::Screen::Editor(Editor::List(_)))
            )
        });
        let d = act(&mut app, win, |p, _| p.app().data.clone().unwrap());
        let keys = |app: &mut HeadlessAppContext, values: &[&'static str]| {
            app.update_window(win.into(), |_, w, cx| {
                w.draw(cx).clear(cx);
                for k in values {
                    w.dispatch_keystroke(gpui::Keystroke::parse(k).unwrap(), cx);
                }
            })
            .unwrap();
            app.run_until_parked();
        };
        let press = |app: &mut HeadlessAppContext, label: &str| {
            EDITOR_BOUNDS.with_borrow_mut(|seen| seen.clear());
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let b = EDITOR_BOUNDS.with_borrow(|seen| {
                *seen
                    .get(label)
                    .unwrap_or_else(|| panic!("Missing editor control {label}: {seen:?}"))
            });
            app.update_window(win.into(), |_, w, cx| {
                let position = b.center();
                w.simulate_mouse_move(position, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                    }),
                    cx,
                );
            })
            .unwrap();
        };
        press(&mut app, "New collection");
        await_view(&mut app, win, |p| {
            matches!(
                &p.app().page,
                Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(_)))
            )
        });
        assert!(d.collections().unwrap().is_empty());
        press(&mut app, "Edit Collection name");
        keys(&mut app, &["d", "r", "a", "m", "a", "enter"]);
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.title=="drama"),
        );
        assert!(
            d.collections().unwrap().is_empty(),
            "field Apply only edits the local draft"
        );
        press(&mut app, "Create Collection");
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::List(c))) if c.len()==1),
        );
        let id = d.collections().unwrap()[0].id.clone();
        act(&mut app, win, |p, cx| {
            p.editor_open(Place::Collection(id.clone()), cx)
        });
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.title=="drama"),
        );
        press(&mut app, "Edit Collection name");
        keys(&mut app, &["x", "enter"]);
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.title=="dramax"),
        );
        assert_eq!(d.collections().unwrap()[0].title, "drama");
        press(&mut app, "Back");
        await_view(&mut app, win, |p| {
            matches!(
                &p.app().page,
                Page::LibraryExtras(super::super::Screen::Editor(Editor::List(_)))
            )
        });
        assert_eq!(d.collections().unwrap()[0].title, "drama");

        // Use the taller real editor viewport to prove both folder Back and Save through
        // their actual controls, and then root Save/reopen.
        act(&mut app, win, |p, cx| {
            p.editor_open(Place::Collection(id.clone()), cx)
        });
        await_view(&mut app, win, |p| {
            matches!(
                &p.app().page,
                Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(_)))
            )
        });
        press(&mut app, "+ Add Folder");
        await_view(&mut app, win, |p| {
            matches!(
                &p.app().page,
                Page::LibraryExtras(super::super::Screen::Editor(Editor::Folder(..)))
            )
        });
        press(&mut app, "Back");
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.folders.is_empty()),
        );
        press(&mut app, "+ Add Folder");
        await_view(&mut app, win, |p| {
            matches!(
                &p.app().page,
                Page::LibraryExtras(super::super::Screen::Editor(Editor::Folder(..)))
            )
        });
        press(&mut app, "Save");
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.folders.len()==1),
        );
        assert!(
            d.collections().unwrap()[0].folders.is_empty(),
            "Folder Save only composes into root draft"
        );
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("collection-editor.png"))
            .unwrap();
        press(&mut app, "Save Changes");
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::List(c))) if c[0].folders.len()==1),
        );
        assert_eq!(d.collections().unwrap()[0].folders.len(), 1);
        let other_key = nuvio_storage::profile_setting_key("collections_json", 2);
        let other_raw = r#"[{"id":"other","title":"Separate fixture profile","untouched":true}]"#;
        d.db.set_setting(&other_key, other_raw).unwrap();
        act(&mut app, win, |p, cx| {
            p.editor_open(Place::Collection(id.clone()), cx)
        });
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.folders.len()==1),
        );
        press(&mut app, "Rows");
        press(&mut app, "Show \"All\" Tab: On");
        assert_eq!(d.collections().unwrap()[0].view_mode, "TABBED_GRID");
        assert!(d.collections().unwrap()[0].show_all_tab);
        press(&mut app, "Save Changes");
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::List(c))) if c[0].view_mode=="ROWS" && !c[0].show_all_tab),
        );
        assert_eq!(d.db.get_setting(&other_key).unwrap().as_deref(), Some(other_raw));

        act(&mut app, win, |p, cx| {
            p.editor_open(Place::Collection(id.clone()), cx)
        });
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.view_mode=="ROWS"),
        );
        press(&mut app, "Edit Collection name");
        keys(&mut app, &["x", "enter"]);
        await_view(
            &mut app,
            win,
            |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.title=="dramax"),
        );
        d.edit_collections(CollectionChange::RenameCollection(id, "Concurrent".into()))
            .unwrap();
        press(&mut app, "Save Changes");
        await_view(&mut app, win, |p| {
            p.app()
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("while this draft was open"))
        });
        assert_eq!(d.collections().unwrap()[0].title, "Concurrent");
        assert_eq!(d.db.get_setting(&other_key).unwrap().as_deref(), Some(other_raw));
    }
    #[test]
    #[ignore = "requires native headless rendering in an isolated offscreen directory"]
    fn real_desktop_collection_editor_reference_states() {
        let base = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("isolated path"));
        assert_eq!(
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
            Some(base.join("config"))
        );
        assert_eq!(
            std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
            Some(base.join("cache"))
        );
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let click = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, x: f32, y: f32| {
            app.update_window(win.into(), |_, w, cx| {
                let position = gpui::point(px(x), px(y));
                w.simulate_mouse_move(position, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                    }),
                    cx,
                );
                w.simulate_mouse_move(gpui::point(px(1009.), px(10.)), cx);
            })
            .unwrap();
        };
        let capture = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, state: &str, height| {
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let shot = app.capture_screenshot(win.into()).unwrap();
            assert_eq!(shot.dimensions(), (1024, height));
            let suffix = if height == 860 { "-tall" } else { "" };
            shot.save(base.join(format!("native-collection-edit-{state}{suffix}.png")))
                .unwrap();
        };
        for height in [576, 860] {
            let root = base.join(format!("collection-reference-{height}-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            let win = app
                .open_window(size(px(1024.), px(height as f32)), move |w, cx| {
                    cx.new(|cx| {
                        let mut player = Player::new(w, cx);
                        player.start_host(move || crate::services::Host::configured(&root, "", ""), cx);
                        player
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            await_view(&mut app, win, |p| {
                p.desktop.as_ref().is_some_and(|a| a.data.is_some() && !a.loading)
            });
            let d = act(&mut app, win, |p, _| p.app().data.clone().unwrap());
            let mut draft = d.begin_collection_draft(None).unwrap();
            let id = draft.root_id().to_owned();
            d.change_collection_draft(&mut draft, CollectionChange::RenameCollection(id, "drama".into()))
                .unwrap();
            let collection = d.save_collection_draft(&draft).unwrap().remove(0);
            let root_id = collection.id.clone();
            let collection = d
                .edit_collections(CollectionChange::NewFolder(root_id.clone(), "Festival".into()))
                .unwrap()
                .remove(0);
            let folder = collection.folders[0].id.clone();
            act(&mut app, win, |p, cx| {
                p.editor_open(Place::Collection(root_id.clone()), cx)
            });
            await_view(
                &mut app,
                win,
                |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(c))) if c.folders.len()==1),
            );
            capture(&mut app, win, "root", height);
            // The folder row is below the original short fold. Navigate by the same
            // production callback at that size; tall proof drives actual pointer.
            if height == 860 {
                click(&mut app, win, 886., 665.);
            } else {
                act(&mut app, win, |p, cx| {
                    p.editor_open(Place::Folder(root_id.clone(), folder.clone()), cx)
                });
            }
            await_view(
                &mut app,
                win,
                |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Folder(_,f))) if f.title=="Festival"),
            );
            capture(&mut app, win, "folder", height);
            click(&mut app, win, 120., 217.);
            await_view(&mut app, win, |p| p.editing_collection_text());
            // Cancel via the existing back path; the typed state is not persisted.
            app.update_window(win.into(), |_, w, cx| {
                for key in ["s", "escape", "escape"] {
                    w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
                }
            })
            .unwrap();
            await_view(
                &mut app,
                win,
                |p| matches!(&p.app().page,Page::LibraryExtras(super::super::Screen::Editor(Editor::Folder(_,f))) if f.title=="Festival"),
            );
            assert_eq!(d.collections().unwrap()[0].folders[0].title, "Festival");
            click(&mut app, win, 512., height as f32 - 38.);
            await_view(&mut app, win, |p| {
                matches!(
                    &p.app().page,
                    Page::LibraryExtras(super::super::Screen::Editor(Editor::Collection(_)))
                )
            });
        }
    }
}
