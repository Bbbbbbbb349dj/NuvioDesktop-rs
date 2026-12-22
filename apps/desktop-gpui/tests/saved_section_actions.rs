#![cfg(feature = "offscreen-fixtures")]
#![allow(dead_code)]
// Synthetic adapters only; no project implementation, private data or network.
extern crate self as nuvio_core;
extern crate self as nuvio_trackers;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};
pub type StorageError = rusqlite::Error;
pub fn profile_setting_key(key: &str, profile: i32) -> String {
    if profile <= 1 {
        key.into()
    } else {
        format!("{key}_{profile}")
    }
}
pub mod library {
    use super::*;
    #[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
    pub struct LibraryItem {
        pub id: String,
        pub kind: String,
        pub name: String,
        pub poster: Option<String>,
        pub release_info: Option<String>,
        pub tracking_provider_id: Option<String>,
        pub tracking_provider_item_id: Option<String>,
        pub tracking_source_url: Option<String>,
        pub saved_at: u64,
    }
    impl LibraryItem {
        pub fn key(&self) -> String {
            format!("{}:{}", self.kind, self.id)
        }
    }
    pub fn is_server_item_id(id: Option<&str>) -> bool {
        id.is_some_and(|x| x.starts_with("srv1:"))
    }
}
use library::LibraryItem;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WatchedItem {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub poster: Option<String>,
    pub release_info: Option<String>,
}
impl WatchedItem {
    pub fn new(id: &str, kind: &str, name: &str, _: Option<i32>, _: Option<i32>) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            name: name.into(),
            poster: None,
            release_info: None,
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct WatchedState {
    items: BTreeSet<String>,
}
impl WatchedState {
    pub fn decode(s: Option<&str>) -> Self {
        s.and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default()
    }
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap()
    }
    pub fn is_poster_watched(&self, k: &str, i: &str) -> bool {
        self.items.contains(&format!("{k}:{i}"))
    }
    pub fn mark(&mut self, items: &[WatchedItem], _: i64) {
        for x in items {
            self.items.insert(format!("{}:{}", x.kind, x.id));
        }
    }
    pub fn unmark(&mut self, items: &[WatchedItem]) {
        for x in items {
            self.items.remove(&format!("{}:{}", x.kind, x.id));
        }
    }
}
pub mod library_sync {
    use super::*;
    pub fn mark_pending(
        tx: &rusqlite::Transaction<'_>,
        p: i32,
        k: &str,
        i: &str,
        deleted: bool,
    ) -> Result<(), StorageError> {
        tx.execute(
            "INSERT OR REPLACE INTO library_pending VALUES (?1,?2,?3,?4)",
            params![p, k, i, deleted],
        )?;
        Ok(())
    }
}
#[path = "../../../crates/nuvio-storage/src/db"]
mod db {
    use super::*;
    #[derive(Clone, Copy)]
    enum PayloadTable {
        Watched,
        WatchProgress,
    }
    impl PayloadTable {
        fn name(self) -> &'static str {
            match self {
                Self::Watched => "watched_items",
                Self::WatchProgress => "watch_progress",
            }
        }
    }
    pub struct Database {
        conn: Mutex<Connection>,
        payload: Mutex<()>,
    }
    impl Database {
        pub fn new() -> Self {
            let c = Connection::open_in_memory().unwrap();
            c.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE library_items(profile_id INTEGER,item_key TEXT,kind TEXT,item_id TEXT,payload TEXT,PRIMARY KEY(profile_id,item_key)); CREATE TABLE watched_items(profile_id INTEGER PRIMARY KEY,payload TEXT); CREATE TABLE watch_progress(profile_id INTEGER PRIMARY KEY,payload TEXT); CREATE TABLE library_pending(profile_id INTEGER,kind TEXT,item_id TEXT,removed INTEGER,PRIMARY KEY(profile_id,kind,item_id));").unwrap();
            Self {
                conn: Mutex::new(c),
                payload: Mutex::new(()),
            }
        }
        fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, StorageError> {
            Ok(self.conn.lock().unwrap())
        }
        fn lock_payload_updates(&self) -> std::sync::MutexGuard<'_, ()> {
            self.payload.lock().unwrap()
        }
        pub fn put(&self, p: i32, i: &LibraryItem) {
            self.lock()
                .unwrap()
                .execute(
                    "INSERT OR REPLACE INTO library_items VALUES (?1,?2,?3,?4,?5)",
                    params![p, i.key(), i.kind, i.id, serde_json::to_string(i).unwrap()],
                )
                .unwrap();
        }
        pub fn load_library_item(
            &self,
            p: i32,
            k: &str,
            i: &str,
        ) -> Result<Option<LibraryItem>, StorageError> {
            {
                let conn = self.lock()?;
                saved_lookup::read(&conn, p, k, i)
            }
        }
        pub fn watched_payload(&self, p: i32) -> Result<Option<String>, StorageError> {
            self.lock()?
                .query_row(
                    "SELECT payload FROM watched_items WHERE profile_id=?1",
                    [p],
                    |r| r.get(0),
                )
                .optional()
        }
        pub fn library(&self, p: i32) -> Vec<LibraryItem> {
            let c = self.lock().unwrap();
            let mut s = c
                .prepare("SELECT payload FROM library_items WHERE profile_id=?1")
                .unwrap();
            s.query_map([p], |r| r.get::<_, String>(0))
                .unwrap()
                .map(|r| serde_json::from_str(&r.unwrap()).unwrap())
                .collect()
        }
        pub fn set_source(&self, p: i32, key: &str, value: &str) {
            assert!(matches!(key, "trakt_settings" | "tracking_settings"));
            self.lock()
                .unwrap()
                .execute(
                    "INSERT OR REPLACE INTO settings VALUES (?1,?2)",
                    params![profile_setting_key(key, p), value],
                )
                .unwrap();
        }
        pub fn set_watched_raw(&self, p: i32, value: &str) {
            self.lock()
                .unwrap()
                .execute(
                    "INSERT OR REPLACE INTO watched_items VALUES (?1,?2)",
                    params![p, value],
                )
                .unwrap();
        }
        pub fn seed_progress(&self, p: i32) {
            self.lock()
                .unwrap()
                .execute(
                    "INSERT INTO watch_progress VALUES (?1,'progress retained')",
                    [p],
                )
                .unwrap();
        }
        pub fn progress(&self, p: i32) -> String {
            self.lock()
                .unwrap()
                .query_row(
                    "SELECT payload FROM watch_progress WHERE profile_id=?1",
                    [p],
                    |r| r.get(0),
                )
                .unwrap()
        }
        pub fn reject_pending(&self) {
            self.lock().unwrap().execute_batch("CREATE TRIGGER fail_pending BEFORE INSERT ON library_pending BEGIN SELECT RAISE(ABORT, 'synthetic pending failure'); END;").unwrap();
        }
        pub fn pending(&self) -> Vec<(i32, String, String, bool)> {
            let c = self.lock().unwrap();
            let mut s = c.prepare("SELECT * FROM library_pending").unwrap();
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        }
    }
    mod saved_lookup {
        use super::*;
        pub fn read(
            c: &Connection,
            p: i32,
            k: &str,
            i: &str,
        ) -> Result<Option<LibraryItem>, StorageError> {
            let raw:Option<String>=c.query_row("SELECT payload FROM library_items WHERE profile_id=?1 AND item_key=?2 AND kind=?3 AND item_id=?4",params![p,format!("{k}:{i}"),k,i],|r|r.get(0)).optional()?;
            raw.map(|v| {
                serde_json::from_str(&v).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })
            })
            .transpose()
        }
    }
    mod saved_actions_guarded;
}
#[path = "../src/services"]
pub mod services {
    use super::*;
    pub type Result<T> = std::result::Result<T, String>;
    fn err(e: StorageError) -> String {
        e.to_string()
    }
    fn now() -> i64 {
        1234
    }
    #[derive(Clone)]
    pub struct Data {
        pub db: Arc<db::Database>,
        pub profile: i32,
        pub images: Option<Arc<()>>,
    }
    impl Data {
        pub fn library(&self) -> Result<Vec<LibraryItem>> {
            Ok(self.db.library(self.profile))
        }
        pub fn library_watch_flags(&self, items: &[LibraryItem]) -> Result<BTreeSet<String>> {
            let s = WatchedState::decode(
                self.db
                    .watched_payload(self.profile)
                    .map_err(err)?
                    .as_deref(),
            );
            Ok(items
                .iter()
                .filter(|x| s.is_poster_watched(&x.kind, &x.id))
                .map(LibraryItem::key)
                .collect())
        }
    }
    pub(crate) mod saved_movie_watch;
}
pub mod locale {
    pub fn tr<'a, T>(_: &T, _: &str, fallback: &'a str) -> &'a str {
        fallback
    }
}
#[path = "../src/desktop"]
mod desktop {
    use super::*;
    use gpui::{
        Context, Div, ElementId, FocusHandle, KeyDownEvent, Pixels, Render, SharedString, Stateful,
        Window, div, prelude::*, px,
    };
    use services::Data;
    use std::{cell::RefCell, collections::BTreeMap, future::Future, rc::Rc};
    #[allow(
        clippy::large_enum_variant,
        reason = "Synthetic adapter preserves the production Page::LibraryExtras shape used by real included modules"
    )]
    pub enum Page {
        LibraryExtras(library_ui::Screen),
        Details,
        Back,
    }
    pub enum Section {
        Library,
    }
    pub struct DisplayFlags;
    impl DisplayFlags {
        fn set_watched_titles(&mut self, _: BTreeSet<String>) {}
    }
    pub struct Artwork;
    impl Artwork {
        fn panel(&self, _: Arc<()>, _: String, _: u32, _: f32) -> Div {
            div()
        }
    }
    pub struct Desktop {
        pub page: Page,
        pub data: Option<Data>,
        pub loading: bool,
        pub notice: Option<String>,
        pub lib: Vec<LibraryItem>,
        pub library_display: DisplayFlags,
        pub artwork: Artwork,
    }
    pub struct Player {
        pub desktop: Desktop,
        pub detail_count: usize,
        pub back_count: usize,
    }
    pub fn rt() -> &'static tokio::runtime::Runtime {
        static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
        RT.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap()
        })
    }
    impl Player {
        pub(crate) fn cancel_test_press(&mut self, cx: &mut Context<Self>) {
            self.cancel_saved_card_press(cx);
        }
        pub(crate) fn menu_open_test(&mut self) -> bool {
            self.saved_section_menu_open()
        }
        fn app(&mut self) -> &mut Desktop {
            &mut self.desktop
        }
        fn open_details(&mut self, _: String, _: String, cx: &mut Context<Self>) {
            self.detail_count += 1;
            cx.notify();
        }
        fn job<T: Send + 'static>(
            &mut self,
            f: impl Future<Output = services::Result<T>> + Send + 'static,
            cx: &mut Context<Self>,
            done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        ) {
            self.desktop.loading = true;
            let h = rt().spawn(f);
            cx.spawn(async move |this, cx| {
                let out = h.await;
                let _ = this.update(cx, |v, cx| {
                    v.desktop.loading = false;
                    match out {
                        Ok(Ok(result)) => done(v, result, cx),
                        x => {
                            v.desktop.notice = Some(
                                if matches!(x, Ok(Err(_))) {
                                    "refused"
                                } else {
                                    "interrupted"
                                }
                                .into(),
                            );
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            cx.notify();
        }
        fn refresh_saved_section(&mut self, cx: &mut Context<Self>) {
            let a = self.app();
            let rows = Arc::new(
                a.data
                    .as_ref()
                    .unwrap()
                    .db
                    .library(a.data.as_ref().unwrap().profile),
            );
            if let Page::LibraryExtras(library_ui::Screen::SavedSection(s)) = &mut a.page {
                s.rows = rows;
                s.focus_pending = true;
            }
            cx.notify()
        }
    }
    pub mod shell {
        pub struct Color;
        impl Color {
            pub fn to_rgb_u32(&self) -> u32 {
                0x222222
            }
        }
        pub struct Palette {
            pub background_card: Color,
        }
        pub fn colors(_: &super::Desktop) -> Palette {
            Palette {
                background_card: Color,
            }
        }
    }
    pub mod view {
        use super::*;
        pub fn col() -> Div {
            div().flex().flex_col()
        }
        pub fn row() -> Div {
            div().flex().flex_row()
        }
        pub fn muted(s: impl Into<SharedString>) -> Div {
            div().child(s.into())
        }
        pub fn button(
            id: impl Into<ElementId>,
            label: impl Into<SharedString>,
            cx: &Context<Player>,
            handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
        ) -> Stateful<Div> {
            let label = label.into();
            let key = label.to_string();
            div()
                .id(id)
                .role(gpui::Role::Button)
                .tab_index(0)
                .cursor_pointer()
                .flex_none()
                .relative()
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |b, _, _, _| {
                            BOUNDS.with_borrow_mut(|m| {
                                m.insert(key.clone(), b);
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(label)
                .on_click(cx.listener(move |v, _, _, cx| handler(v, cx)))
        }
    }
    thread_local! {pub static BOUNDS:RefCell<BTreeMap<String,gpui::Bounds<Pixels>>>=Default::default();}
    pub mod catalog {} // synthetic module names matching new module imports
    #[path = "library"]
    pub mod library_ui {
        pub enum Screen {
            SavedSection(saved::expanded::SavedSection),
        }
        #[path = "saved"]
        pub mod saved {
            pub mod action_gate;
            pub mod card_intent;
            pub mod expanded_overlay;
            #[path = "expanded"]
            pub mod expanded {
                use super::super::super::*;
                use crate::desktop::library_ui::Screen;
                use crate::services::{Data, Result};
                pub type CardKey = (String, String);
                #[derive(Clone)]
                pub struct SavedOwner {
                    db: Arc<db::Database>,
                    profile: i32,
                }
                impl SavedOwner {
                    pub fn check_binding(&self, d: &Data) -> Result<()> {
                        if Arc::ptr_eq(&self.db, &d.db) && self.profile == d.profile {
                            Ok(())
                        } else {
                            Err("stale".into())
                        }
                    }
                    pub fn check_card(&self, d: &Data, kind: &str, id: &str) -> Result<()> {
                        self.check_binding(d)?;
                        if d.db
                            .load_library_item(d.profile, kind, id)
                            .map_err(|e| e.to_string())?
                            .is_some()
                        {
                            Ok(())
                        } else {
                            Err("stale".into())
                        }
                    }
                }
                #[derive(Clone, Default)]
                pub struct RouteEpoch(Rc<()>);
                impl RouteEpoch {
                    fn same(&self, o: &Self) -> bool {
                        Rc::ptr_eq(&self.0, &o.0)
                    }
                }
                #[derive(Clone, Copy)]
                pub struct GridLayout {
                    pub cell: f32,
                    pub artwork: f32,
                }
                pub struct SavedSection {
                    pub owner: SavedOwner,
                    pub route: RouteEpoch,
                    pub rows: Arc<Vec<LibraryItem>>,
                    actions: actions::Actions,
                    pub focus_pending: bool,
                    pub focus: FocusHandle,
                    pub layout: std::cell::Cell<GridLayout>,
                }
                impl SavedSection {
                    pub fn new(d: &Data, cx: &mut Context<Player>) -> Self {
                        Self {
                            owner: SavedOwner {
                                db: d.db.clone(),
                                profile: d.profile,
                            },
                            route: Default::default(),
                            rows: Arc::new(d.db.library(d.profile)),
                            actions: actions::Actions::new(cx),
                            focus_pending: true,
                            focus: cx.focus_handle(),
                            layout: std::cell::Cell::new(GridLayout {
                                cell: 150.,
                                artwork: 200.,
                            }),
                        }
                    }
                    fn visible_index(&self, k: &str, i: &str) -> Option<usize> {
                        self.rows.iter().position(|x| x.kind == k && x.id == i)
                    }
                    fn note_activation(&mut self, _: &str, _: &str) {
                        self.focus_pending = true
                    }
                    fn bound(&self, a: &Desktop) -> bool {
                        a.data
                            .as_ref()
                            .is_some_and(|d| self.owner.check_binding(d).is_ok())
                    }
                }
                pub mod actions;
            }
        }
    }
    use library_ui::saved::{card_intent::Input, expanded::actions};
    impl Render for Player {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut root = div()
                .id("root")
                .relative()
                .size_full()
                .on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| {
                    v.move_saved_card_press(e.position, cx)
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|v, _, _, cx| v.saved_card_up(None, Input::Primary, cx)),
                )
                .on_mouse_up(
                    gpui::MouseButton::Right,
                    cx.listener(|v, _, _, cx| v.saved_card_up(None, Input::Secondary, cx)),
                )
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, _, cx| {
                    if v.saved_section_action_key(e, cx) {
                        return;
                    }
                    if e.keystroke.key == "escape" {
                        v.back_count += 1;
                        cx.notify();
                        cx.stop_propagation()
                    }
                }));
            if let Page::LibraryExtras(library_ui::Screen::SavedSection(s)) = &mut self.desktop.page
            {
                if !s.set_menu_focus(w, cx) && std::mem::take(&mut s.focus_pending) {
                    s.focus.focus(w, cx);
                }
                for (index, item) in s.rows.iter().enumerate() {
                    let k = item.kind.clone();
                    let i = item.id.clone();
                    let k2 = k.clone();
                    let i2 = i.clone();
                    let k3 = k.clone();
                    let i3 = i.clone();
                    let k4 = k.clone();
                    let i4 = i.clone();
                    let key = item.key();
                    let anchor = key.clone();
                    let k5 = k.clone();
                    let i5 = i.clone();
                    let mut card = div()
                        .id(key)
                        .w(px(150.))
                        .h(px(200.))
                        .relative()
                        .bg(gpui::rgb(0x444444))
                        .child(item.name.clone())
                        .child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |b, _, _, _| {
                                    BOUNDS.with_borrow_mut(|m| {
                                        m.insert(anchor.clone(), b);
                                    });
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                v.saved_card_down(&k, &i, Input::Primary, e.position, cx);
                                cx.stop_propagation()
                            }),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                v.saved_card_down(&k2, &i2, Input::Secondary, e.position, cx);
                                cx.stop_propagation()
                            }),
                        )
                        .on_mouse_up(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                v.saved_card_up(Some((&k3, &i3)), Input::Primary, cx);
                                cx.stop_propagation()
                            }),
                        )
                        .on_mouse_up(
                            gpui::MouseButton::Right,
                            cx.listener(move |v, _, _, cx| {
                                v.saved_card_up(Some((&k4, &i4)), Input::Secondary, cx);
                                cx.stop_propagation()
                            }),
                        )
                        .on_key_down(cx.listener(move |v, e: &KeyDownEvent, _, cx| {
                            if !e.is_held && e.keystroke.key == "f10" && e.keystroke.modifiers.shift
                            {
                                v.open_saved_section_actions(k5.clone(), i5.clone(), cx);
                                cx.stop_propagation()
                            }
                        }));
                    if index == 0 {
                        card = card.track_focus(&s.focus)
                    }
                    root = root.child(card);
                }
            }
            if let Some(overlay) = actions::overlay(&self.desktop, 900., 800., cx) {
                root = root.child(overlay)
            }
            root
        }
    }
}
use desktop::{BOUNDS, Desktop, Page, Player, library_ui};
use gpui::{
    Context, HeadlessAppContext, InputEvent, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, WindowHandle, prelude::*, px, size,
};
fn item(kind: &str, id: &str, name: &str) -> LibraryItem {
    LibraryItem {
        kind: kind.into(),
        id: id.into(),
        name: name.into(),
        saved_at: 1,
        ..Default::default()
    }
}
fn setup() -> (HeadlessAppContext, WindowHandle<Player>, services::Data) {
    let db = Arc::new(db::Database::new());
    let a = item("movie", "synthetic", "Synthetic Movie");
    db.put(1, &a);
    db.put(2, &a);
    db.put(1, &item("series", "synthetic", "Other kind"));
    db.seed_progress(1);
    db.seed_progress(2);
    let d = services::Data {
        db,
        profile: 1,
        images: None,
    };
    let d0 = d.clone();
    let mut app = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let win = app
        .open_window(size(px(900.), px(800.)), move |_, cx| {
            cx.new(|cx| {
                let s = library_ui::saved::expanded::SavedSection::new(&d0, cx);
                Player {
                    desktop: Desktop {
                        page: Page::LibraryExtras(library_ui::Screen::SavedSection(s)),
                        data: Some(d0),
                        loading: false,
                        notice: None,
                        lib: vec![],
                        library_display: desktop::DisplayFlags,
                        artwork: desktop::Artwork,
                    },
                    detail_count: 0,
                    back_count: 0,
                }
            })
        })
        .unwrap();
    app.simulate_window_scale_factor_change(win.into(), 1.);
    check(&mut app, win, |_, _| {});
    (app, win, d)
}
fn check(
    app: &mut HeadlessAppContext,
    w: WindowHandle<Player>,
    f: impl FnOnce(&mut Player, &mut Context<Player>),
) {
    app.update_window(w.into(), |root, win, cx| {
        root.downcast::<Player>().ok().unwrap().update(cx, f);
        win.draw(cx).clear(cx);
    })
    .unwrap()
}
fn wait_for(
    app: &mut HeadlessAppContext,
    w: WindowHandle<Player>,
    label: &str,
    mut predicate: impl FnMut() -> bool,
) {
    let start = std::time::Instant::now();
    loop {
        app.run_until_parked();
        check(app, w, |_, _| {});
        if predicate() {
            return;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(8),
            "synthetic visible state timed out: {label}; bounds={:?}",
            BOUNDS.with_borrow(|m| m.keys().cloned().collect::<Vec<_>>())
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn pos(s: &str) -> gpui::Point<Pixels> {
    BOUNDS.with_borrow(|m| m[s].center())
}
fn down(
    app: &mut HeadlessAppContext,
    w: WindowHandle<Player>,
    p: gpui::Point<Pixels>,
    button: MouseButton,
) {
    app.update_window(w.into(), |_, win, cx| {
        win.dispatch_event(
            MouseDownEvent {
                button,
                position: p,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        win.draw(cx).clear(cx);
    })
    .unwrap();
    app.run_until_parked()
}
fn up(
    app: &mut HeadlessAppContext,
    w: WindowHandle<Player>,
    p: gpui::Point<Pixels>,
    button: MouseButton,
) {
    app.update_window(w.into(), |_, win, cx| {
        win.dispatch_event(
            MouseUpEvent {
                button,
                position: p,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        win.draw(cx).clear(cx);
    })
    .unwrap();
    app.run_until_parked()
}
fn click(app: &mut HeadlessAppContext, w: WindowHandle<Player>, p: gpui::Point<Pixels>) {
    down(app, w, p, MouseButton::Left);
    up(app, w, p, MouseButton::Left)
}
fn key(app: &mut HeadlessAppContext, w: WindowHandle<Player>, k: &'static str) {
    app.update_window(w.into(), |_, win, cx| {
        win.dispatch_event(
            KeyDownEvent {
                keystroke: Keystroke::parse(k).unwrap(),
                is_held: false,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
        win.draw(cx).clear(cx);
    })
    .unwrap();
    app.run_until_parked()
}
#[test]
fn actual_primary_hold_secondary_mark_remove_and_back() {
    let (mut app, w, d) = setup();
    let card = pos("movie:synthetic");
    click(&mut app, w, card);
    check(&mut app, w, |v, _| assert_eq!(v.detail_count, 1));
    BOUNDS.with_borrow_mut(|m| m.clear());
    down(&mut app, w, card, MouseButton::Right);
    wait_for(&mut app, w, "right press menu", || {
        BOUNDS.with_borrow(|m| m.contains_key("Mark as watched"))
    });
    up(&mut app, w, card, MouseButton::Right);
    check(&mut app, w, |v, _| {
        assert_eq!(v.detail_count, 1);
        assert_eq!(v.saved_action_debug_state(), Some((true, false, true)));
    });
    click(&mut app, w, pos("Mark as watched"));
    wait_for(&mut app, w, "mark action", || {
        WatchedState::decode(d.db.watched_payload(1).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    });
    assert_eq!(d.db.progress(1), "progress retained");
    assert!(
        !WatchedState::decode(d.db.watched_payload(2).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    );
    wait_for(&mut app, w, "grid return", || {
        BOUNDS.with_borrow(|m| m.contains_key("movie:synthetic"))
    });
    BOUNDS.with_borrow_mut(|m| m.clear());
    down(&mut app, w, card, MouseButton::Left);
    app.advance_clock(std::time::Duration::from_millis(550));
    wait_for(&mut app, w, "primary hold menu", || {
        BOUNDS.with_borrow(|m| m.contains_key("Mark as unwatched"))
    });
    up(&mut app, w, card, MouseButton::Left);
    check(&mut app, w, |v, _| assert_eq!(v.detail_count, 1));
    key(&mut app, w, "escape");
    check(&mut app, w, |v, _| assert_eq!(v.back_count, 0));
    key(&mut app, w, "escape");
    check(&mut app, w, |v, _| assert_eq!(v.back_count, 1));
    BOUNDS.with_borrow_mut(|m| m.clear());
    down(&mut app, w, card, MouseButton::Right);
    wait_for(&mut app, w, "second right press menu", || {
        BOUNDS.with_borrow(|m| m.contains_key("Remove from Library"))
    });
    up(&mut app, w, card, MouseButton::Right);
    click(&mut app, w, pos("Remove from Library"));
    wait_for(&mut app, w, "remove action", || {
        d.db.load_library_item(1, "movie", "synthetic")
            .unwrap()
            .is_none()
    });
    assert!(
        d.db.load_library_item(2, "movie", "synthetic")
            .unwrap()
            .is_some()
    );
    assert!(
        d.db.load_library_item(1, "series", "synthetic")
            .unwrap()
            .is_some()
    );
    assert_eq!(
        d.db.pending(),
        vec![(1, "movie".into(), "synthetic".into(), true)]
    );
    assert_eq!(d.db.progress(1), "progress retained");
}
#[test]
fn actual_new_guarded_methods_sqlite() {
    let db = db::Database::new();
    let i = item("movie", "x", "Synthetic");
    db.put(1, &i);
    db.put(2, &i);
    db.seed_progress(1);
    let mut replacement = i.clone();
    replacement.saved_at = 2;
    db.put(1, &replacement);
    assert!(
        !db.remove_saved_item_if_current(1, &i, &[None, None])
            .unwrap()
    );
    assert!(
        db.update_saved_watched_if_current::<()>(1, &i, &[None, None], |_| panic!(
            "stale callback ran"
        ))
        .unwrap()
        .is_none()
    );
    let d = services::Data {
        db: Arc::new(db),
        profile: 1,
        images: None,
    };
    d.set_saved_movie_watched(&replacement, &[None, None], false, true)
        .unwrap();
    assert_eq!(d.db.progress(1), "progress retained");
    assert!(
        d.set_saved_movie_watched(&replacement, &[None, None], false, true)
            .is_err()
    );
    assert!(
        d.db.remove_saved_item_if_current(1, &replacement, &[None, None])
            .unwrap()
    );
    assert!(d.db.load_library_item(2, "movie", "x").unwrap().is_some());
    assert_eq!(d.db.pending(), vec![(1, "movie".into(), "x".into(), true)]);
}

fn grid_focused(app: &mut HeadlessAppContext, w: WindowHandle<Player>) -> bool {
    let mut result = false;
    app.update_window(w.into(), |root, win, cx| {
        root.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
            if let Page::LibraryExtras(library_ui::Screen::SavedSection(s)) = &v.desktop.page {
                result = win.focused(cx).as_ref() == Some(&s.focus)
            }
        })
    })
    .unwrap();
    result
}
fn wait_grid_focus(app: &mut HeadlessAppContext, w: WindowHandle<Player>) {
    let start = std::time::Instant::now();
    loop {
        app.run_until_parked();
        check(app, w, |_, _| {});
        if grid_focused(app, w) {
            return;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(8),
            "grid focus restoration timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[test]
fn keyboard_options_outside_dismiss_and_focus_restore() {
    let (mut app, w, d) = setup();
    assert!(grid_focused(&mut app, w));
    BOUNDS.with_borrow_mut(|m| m.clear());
    key(&mut app, w, "shift-f10");
    wait_for(&mut app, w, "keyboard options", || {
        BOUNDS.with_borrow(|m| m.contains_key("Mark as watched"))
    });
    assert!(!grid_focused(&mut app, w));
    key(&mut app, w, "down");
    key(&mut app, w, "enter");
    wait_for(&mut app, w, "keyboard mark", || {
        WatchedState::decode(d.db.watched_payload(1).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    });
    wait_grid_focus(&mut app, w);
    assert!(grid_focused(&mut app, w));
    BOUNDS.with_borrow_mut(|m| m.clear());
    key(&mut app, w, "shift-f10");
    wait_for(&mut app, w, "keyboard unmark options", || {
        BOUNDS.with_borrow(|m| m.contains_key("Mark as unwatched"))
    });
    key(&mut app, w, "down");
    key(&mut app, w, "enter");
    wait_for(&mut app, w, "keyboard unmark", || {
        !WatchedState::decode(d.db.watched_payload(1).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    });
    wait_grid_focus(&mut app, w);
    assert!(grid_focused(&mut app, w));
    BOUNDS.with_borrow_mut(|m| m.clear());
    key(&mut app, w, "shift-f10");
    wait_for(&mut app, w, "outside dismissal menu", || {
        BOUNDS.with_borrow(|m| m.contains_key("Mark as watched"))
    });
    click(&mut app, w, gpui::point(px(5.), px(5.)));
    check(&mut app, w, |v, _| {
        assert_eq!(v.saved_action_debug_state(), Some((false, false, false)))
    });
    assert!(grid_focused(&mut app, w));
    assert!(
        d.db.load_library_item(1, "movie", "synthetic")
            .unwrap()
            .is_some()
    );
    assert!(d.db.pending().is_empty());
}
#[test]
fn actual_guarded_remove_rolls_back_if_pending_fails() {
    let db = db::Database::new();
    let i = item("movie", "x", "Synthetic");
    db.put(1, &i);
    db.seed_progress(1);
    db.reject_pending();
    assert!(
        db.remove_saved_item_if_current(1, &i, &[None, None])
            .is_err()
    );
    assert_eq!(db.load_library_item(1, "movie", "x").unwrap(), Some(i));
    assert!(db.pending().is_empty());
    assert_eq!(db.progress(1), "progress retained");
}

#[test]
fn actual_cancel_hook_swallows_hold_release_and_recovers_short_click() {
    let (mut app, w, d) = setup();
    let card = pos("movie:synthetic");
    BOUNDS.with_borrow_mut(|m| m.clear());
    down(&mut app, w, card, MouseButton::Left);
    // Exercise the exact host cancellation hook, not a simulated OS activation
    // event: the headless harness has no real platform window activation.
    check(&mut app, w, |v, cx| {
        v.cancel_test_press(cx);
        assert_eq!(v.saved_action_debug_state(), Some((false, true, false)));
        assert!(!v.menu_open_test());
        v.cancel_test_press(cx);
    });
    app.advance_clock(std::time::Duration::from_millis(550));
    app.run_until_parked();
    check(&mut app, w, |v, _| {
        assert!(!v.menu_open_test());
        assert_eq!(v.detail_count, 0);
    });
    assert!(!BOUNDS.with_borrow(|m| m.contains_key("Remove from Library")));
    up(&mut app, w, card, MouseButton::Left);
    check(&mut app, w, |v, _| {
        assert_eq!(v.saved_action_debug_state(), Some((false, false, false)));
        assert_eq!(v.detail_count, 0);
    });
    click(&mut app, w, card);
    check(&mut app, w, |v, _| assert_eq!(v.detail_count, 1));
    assert!(d.db.pending().is_empty());
    assert_eq!(d.db.progress(1), "progress retained");
}

#[test]
fn actual_provider_source_choices_and_stale_snapshots_are_independent() {
    let (mut app, w, d) = setup();
    let card = pos("movie:synthetic");
    let local_library = r#"{"watchProgressSource":"TRAKT","librarySourceMode":"LOCAL"}"#;
    let local_progress = r#"{"watchProgressSource":"NUVIO_SYNC","librarySourceMode":"SIMKL"}"#;
    let both_local = r#"{"watchProgressSource":"NUVIO_SYNC","librarySourceMode":"LOCAL"}"#;
    d.db.set_source(1, "tracking_settings", local_library);
    d.db.set_source(2, "trakt_settings", local_progress);
    let item =
        d.db.load_library_item(1, "movie", "synthetic")
            .unwrap()
            .unwrap();
    let (old, _) = d.db.saved_action_snapshot(1, &item).unwrap().unwrap();
    assert_eq!(d.db.saved_local_sources(&old), (true, false));
    assert!(d.set_saved_movie_watched(&item, &old, false, true).is_err());
    BOUNDS.with_borrow_mut(|m| m.clear());
    down(&mut app, w, card, MouseButton::Right);
    wait_for(&mut app, w, "local library only", || {
        BOUNDS.with_borrow(|m| m.contains_key("Remove from Library"))
    });
    up(&mut app, w, card, MouseButton::Right);
    check(&mut app, w, |v, _| {
        assert_eq!(v.saved_action_debug_state(), Some((true, false, false)))
    });
    // Adding the canonical source after the visible menu revokes the exact snapshots.
    d.db.set_source(1, "trakt_settings", local_progress);
    click(&mut app, w, pos("Remove from Library"));
    let start = std::time::Instant::now();
    loop {
        app.run_until_parked();
        let mut refused = false;
        check(&mut app, w, |v, _| {
            refused = !v.desktop.loading && v.desktop.notice.as_deref() == Some("refused")
        });
        if refused {
            break;
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(8));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(d.db.pending().is_empty());
    assert!(!d.db.remove_saved_item_if_current(1, &item, &old).unwrap());
    assert_eq!(
        d.db.load_library_item(1, "movie", "synthetic").unwrap(),
        Some(item.clone())
    );
    let (new, _) = d.db.saved_action_snapshot(1, &item).unwrap().unwrap();
    assert_eq!(d.db.saved_local_sources(&new), (false, true));
    assert!(!d.db.remove_saved_item_if_current(1, &item, &new).unwrap());
    d.db.set_source(1, "tracking_settings", both_local); // even legacy-row changes revoke menu
    assert!(d.set_saved_movie_watched(&item, &new, false, true).is_err());
    let (current, _) = d.db.saved_action_snapshot(1, &item).unwrap().unwrap();
    assert_eq!(d.db.saved_local_sources(&current), (false, true));
    // Genuine native selection with local-watch-only source: default selection
    // is the only enabled action, not the disabled Remove row.
    BOUNDS.with_borrow_mut(|m| m.clear());
    down(&mut app, w, card, MouseButton::Right);
    wait_for(&mut app, w, "local watched only menu", || {
        BOUNDS.with_borrow(|m| m.contains_key("Mark as watched"))
    });
    up(&mut app, w, card, MouseButton::Right);
    key(&mut app, w, "enter");
    wait_for(&mut app, w, "local watched-only keyboard selection", || {
        WatchedState::decode(d.db.watched_payload(1).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    });
    assert!(
        WatchedState::decode(d.db.watched_payload(1).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    );
    assert_eq!(d.db.progress(1), "progress retained");
    assert!(d.db.pending().is_empty());
    assert!(
        d.db.load_library_item(2, "movie", "synthetic")
            .unwrap()
            .is_some()
    );
}
#[test]
fn malformed_source_and_noncanonical_watched_are_refused_without_data_loss() {
    let (_, _, d) = setup();
    let item =
        d.db.load_library_item(1, "movie", "synthetic")
            .unwrap()
            .unwrap();
    let local = r#"{"watchProgressSource":"NUVIO_SYNC","librarySourceMode":"LOCAL"}"#;
    for invalid in [
        "{}",
        "null",
        r#"{"watchProgressSource":"NUVIO_SYNC","watchProgressSource":"TRAKT","librarySourceMode":"LOCAL"}"#,
        r#"{"watchProgressSource":"UNKNOWN","librarySourceMode":"LOCAL"}"#,
        "invalid",
    ] {
        d.db.set_source(1, "trakt_settings", invalid);
        let (s, _) = d.db.saved_action_snapshot(1, &item).unwrap().unwrap();
        assert_eq!(d.db.saved_local_sources(&s), (false, false));
        assert!(!d.db.remove_saved_item_if_current(1, &item, &s).unwrap());
        assert!(d.set_saved_movie_watched(&item, &s, false, true).is_err());
    }
    d.db.set_source(1, "trakt_settings", &"x".repeat(65537));
    let (s, _) = d.db.saved_action_snapshot(1, &item).unwrap().unwrap();
    assert_eq!(d.db.saved_local_sources(&s), (false, false));
    d.db.set_source(1, "trakt_settings", local);
    d.db.set_source(1, "tracking_settings", local);
    let (s, _) = d.db.saved_action_snapshot(1, &item).unwrap().unwrap();
    assert_eq!(d.db.saved_local_sources(&s), (true, true));
    for invalid in [
        "",
        "not json",
        r#"{"items":[],"unknown":123}"#,
        r#"{"items":[],"items":[]}"#,
    ] {
        d.db.set_watched_raw(1, invalid);
        assert!(d.set_saved_movie_watched(&item, &s, false, true).is_err());
        assert_eq!(d.db.watched_payload(1).unwrap().as_deref(), Some(invalid));
    }
    assert_eq!(d.db.progress(1), "progress retained");
    assert!(d.db.pending().is_empty());
    // Existing equivalent whitespace-only JSON is safe; commit preserves all other data.
    d.db.set_watched_raw(1, "{ \"items\": [ ] }");
    d.set_saved_movie_watched(&item, &s, false, true).unwrap();
    assert!(
        WatchedState::decode(d.db.watched_payload(1).unwrap().as_deref())
            .is_poster_watched("movie", "synthetic")
    );
    let oversized = "x".repeat(4 * 1024 * 1024 + 1);
    d.db.set_watched_raw(1, &oversized);
    assert!(d.set_saved_movie_watched(&item, &s, false, true).is_err());
    assert_eq!(
        d.db.watched_payload(1).unwrap().as_deref(),
        Some(oversized.as_str())
    );
    d.db.set_watched_raw(1, r#"{"items":[],"items":[]}"#);
    // Corrupt watched data does not silently rewrite, nor veto a distinct local Remove.
    assert!(d.db.remove_saved_item_if_current(1, &item, &s).unwrap());
    assert_eq!(
        d.db.watched_payload(1).unwrap().as_deref(),
        Some(r#"{"items":[],"items":[]}"#)
    );
    assert_eq!(d.db.progress(1), "progress retained");
}
