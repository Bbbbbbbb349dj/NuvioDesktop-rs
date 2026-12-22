#![cfg(all(test, feature = "offscreen-fixtures"))]
#![allow(dead_code)]
// Independent synthetic interfaces for typechecking/exercising the newly authored module.
// No existing application source or runtime profile/account data is copied here.
extern crate self as nuvio_core;
extern crate self as nuvio_storage;
extern crate self as nuvio_trackers;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
pub mod library {
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct LibraryItem {
        pub kind: String,
        pub id: String,
        pub name: String,
        pub media_category: Option<String>,
        pub poster: Option<String>,
        pub release_info: Option<String>,
        pub tracking_provider_id: Option<String>,
        pub tracking_provider_item_id: Option<String>,
        pub tracking_source_url: Option<String>,
    }
    impl LibraryItem {
        pub fn key(&self) -> String {
            format!("{}:{}", self.kind, self.id)
        }
    }
}
use library::LibraryItem;
// The original four tests use synthetic route/membership adapters only.
// Actual new watched/storage mutations are exercised in saved_section_actions.rs.
#[derive(Default)]
pub struct WatchedState;
impl WatchedState {
    pub fn decode(_: Option<&str>) -> Self {
        Self
    }
    pub fn is_poster_watched(&self, _: &str, _: &str) -> bool {
        false
    }
    pub fn active_source(&self) -> Option<&str> {
        None
    }
}

#[derive(Default)]
pub struct Database {
    entries: Mutex<BTreeMap<i32, Vec<LibraryItem>>>,
    snapshots: AtomicUsize,
    point_reads: AtomicUsize,
}
type SavedActionSnapshot = ([Option<String>; 2], Option<String>);
impl Database {
    fn insert(&self, p: i32, item: LibraryItem) {
        self.entries
            .lock()
            .unwrap()
            .entry(p)
            .or_default()
            .push(item)
    }
    fn remove(&self, p: i32, k: &str, id: &str) {
        self.entries
            .lock()
            .unwrap()
            .entry(p)
            .or_default()
            .retain(|r| r.kind != k || r.id != id);
    }
    pub fn watched_payload(&self, _: i32) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn saved_local_sources(&self, _: &[Option<String>; 2]) -> (bool, bool) {
        (true, true)
    }
    pub fn saved_action_snapshot(
        &self,
        p: i32,
        expected: &LibraryItem,
    ) -> Result<Option<SavedActionSnapshot>, String> {
        Ok((self
            .load_library_item(p, &expected.kind, &expected.id)?
            .as_ref()
            == Some(expected))
        .then_some(([None, None], None)))
    }
    pub fn remove_saved_item_if_current(
        &self,
        p: i32,
        expected: &LibraryItem,
        _: &[Option<String>; 2],
    ) -> Result<bool, String> {
        let mut map = self.entries.lock().unwrap();
        let rows = map.entry(p).or_default();
        let Some(index) = rows.iter().position(|x| x == expected) else {
            return Ok(false);
        };
        rows.remove(index);
        Ok(true)
    }
    pub fn load_library(&self, p: i32) -> Result<Vec<LibraryItem>, String> {
        self.snapshots.fetch_add(1, Ordering::Relaxed);
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(&p)
            .cloned()
            .unwrap_or_default())
    }
    pub fn load_library_item(
        &self,
        p: i32,
        k: &str,
        id: &str,
    ) -> Result<Option<LibraryItem>, String> {
        self.point_reads.fetch_add(1, Ordering::Relaxed);
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(&p)
            .and_then(|r| r.iter().find(|r| r.kind == k && r.id == id))
            .cloned())
    }
}
pub mod services {
    use super::*;
    pub type Result<T> = std::result::Result<T, String>;
    #[derive(Clone)]
    pub struct Poster {
        pub width_dp: i32,
        pub catalog_landscape_mode_enabled: bool,
    }
    impl Default for Poster {
        fn default() -> Self {
            Self {
                width_dp: 126,
                catalog_landscape_mode_enabled: false,
            }
        }
    }
    #[derive(Clone)]
    pub struct Data {
        pub db: Arc<Database>,
        pub profile: i32,
        pub poster: Poster,
        pub images: Option<Arc<()>>,
    }
    pub mod saved_movie_watch {
        pub fn checked_local_watched(_: Option<&str>) -> Option<crate::WatchedState> {
            Some(crate::WatchedState)
        }
        pub fn is_local_saved_target(item: &crate::LibraryItem) -> bool {
            !item.id.starts_with("srv1:")
                && item.tracking_provider_id.is_none()
                && item.tracking_provider_item_id.is_none()
                && item.tracking_source_url.is_none()
        }
    }
    impl Data {
        pub fn library_watch_flags(
            &self,
            _: &[LibraryItem],
        ) -> Result<std::collections::BTreeSet<String>> {
            Ok(Default::default())
        }
        pub fn set_saved_movie_watched(
            &self,
            _: &LibraryItem,
            _: &[Option<String>; 2],
            _: bool,
            _: bool,
        ) -> Result<()> {
            Err("Original grid harness has no watched writer; see real synthetic SQLite action suite.".into())
        }
        pub fn library(&self) -> Result<Vec<LibraryItem>> {
            self.db.load_library(self.profile)
        }
    }
}
pub mod locale {
    pub fn tr(_: &gpui::App, _: &str, english: &'static str) -> &'static str {
        english
    }
}
#[path = "../src/desktop"]
mod desktop {
    use super::*;
    use gpui::{Context, Div, KeyDownEvent, Render, Window, div, prelude::*, px};
    thread_local! {
        static BUTTON_BOUNDS: std::cell::RefCell<BTreeMap<String,gpui::Bounds<gpui::Pixels>>>=Default::default();
        static CARD_BOUNDS: std::cell::RefCell<BTreeMap<String,gpui::Bounds<gpui::Pixels>>>=Default::default();
        static BUILDS: std::cell::Cell<usize>=const{std::cell::Cell::new(0)};
    }
    #[derive(Clone)]
    enum Section {
        Library,
    }
    #[derive(Clone)]
    #[allow(
        clippy::large_enum_variant,
        reason = "Synthetic adapter preserves the production Page::LibraryExtras shape used by real included modules"
    )]
    enum Page {
        Section(Section),
        LibraryExtras(library::Screen),
        Details(String, String),
    }
    struct Artwork;
    impl Artwork {
        fn panel(&self, _: Arc<()>, _: String, _: u32, _: f32) -> Div {
            div()
        }
    }
    #[allow(dead_code, reason = "This screen uses one kind of scroll container")]
    mod scrollbar;
    mod shell {
        pub struct Color;
        impl Color {
            pub fn to_rgb_u32(&self) -> u32 {
                0x222222
            }
        }
        pub struct Palette {
            pub background_card: Color,
            pub secondary: Color,
        }
        pub fn colors(_: &super::Desktop) -> Palette {
            Palette {
                background_card: Color,
                secondary: Color,
            }
        }
    }
    fn rt() -> &'static tokio::runtime::Runtime {
        static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
        RT.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap()
        })
    }
    struct Desktop {
        page: Page,
        back: Vec<Page>,
        data: Option<services::Data>,
        lib: Vec<LibraryItem>,
        library_display: library::saved::Display,
        loading: bool,
        artwork: Artwork,
        notice: Option<String>,
    }
    impl Desktop {
        fn navigate(&mut self, new: Page, push: bool) {
            if let Page::LibraryExtras(library::Screen::SavedSection(s)) = &mut self.page {
                s.reset_actions();
            }
            if push {
                self.back.push(self.page.clone());
            }
            self.page = new;
        }
    }
    type Pending = Box<dyn FnOnce(&mut Player, &mut Context<Player>)>;
    struct Player {
        desktop: Option<Desktop>,
        delay: bool,
        pending: Vec<Pending>,
    }
    impl Player {
        fn app(&mut self) -> &mut Desktop {
            self.desktop.as_mut().unwrap()
        }
        fn job<T: Send + 'static>(
            &mut self,
            f: impl Future<Output = services::Result<T>> + Send + 'static,
            cx: &mut Context<Self>,
            done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        ) {
            use std::{
                pin::pin,
                task::{Context as TaskContext, Poll, Waker},
            };
            let mut f = pin!(f);
            match f.as_mut().poll(&mut TaskContext::from_waker(Waker::noop())) {
                Poll::Ready(Ok(v)) => {
                    if std::mem::take(&mut self.delay) {
                        self.pending.push(Box::new(move |p, cx| done(p, v, cx)));
                    } else {
                        done(self, v, cx)
                    }
                }
                Poll::Ready(Err(_)) => {}
                Poll::Pending => panic!("Synthetic local job must complete immediately"),
            }
        }
        fn back_screen(&mut self, cx: &mut Context<Self>) {
            if self.dismiss_saved_section_actions(cx) {
                return;
            }
            if let Some(p) = self.desktop.as_mut().unwrap().back.pop() {
                self.desktop.as_mut().unwrap().page = p;
                if matches!(
                    self.desktop.as_mut().unwrap().page,
                    Page::LibraryExtras(library::Screen::SavedSection(_))
                ) {
                    self.refresh_saved_section(cx)
                }
            }
            cx.notify();
        }
        fn open_details(&mut self, k: String, id: String, cx: &mut Context<Self>) {
            self.fake_details(k, id, cx)
        }
        fn fake_details(&mut self, k: String, id: String, cx: &mut Context<Self>) {
            let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                &self.desktop.as_ref().unwrap().page
            else {
                return;
            };
            let Some(owner) = s.card_owner(self.desktop.as_ref().unwrap(), &k, &id) else {
                return;
            };
            let Some(d) = &self.desktop.as_ref().unwrap().data else {
                return;
            };
            if owner.check_card(d, &k, &id).is_err() {
                return;
            }
            let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                &mut self.desktop.as_mut().unwrap().page
            else {
                unreachable!()
            };
            s.note_activation(&k, &id);
            self.desktop
                .as_mut()
                .unwrap()
                .navigate(Page::Details(k, id), true);
            cx.notify();
        }
    }
    impl Render for Player {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.apply_saved_section_focus(w, cx);
            let width: f32 = w.viewport_size().width.into();
            let height: f32 = w.viewport_size().height.into();
            let root = div()
                .id("test-route")
                .flex()
                .flex_col()
                .size_full()
                .on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| {
                    v.move_saved_card_press(e.position, cx)
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        v.saved_card_up(None, library::saved::card_intent::Input::Primary, cx)
                    }),
                )
                .on_mouse_up(
                    gpui::MouseButton::Right,
                    cx.listener(|v, _, _, cx| {
                        v.saved_card_up(None, library::saved::card_intent::Input::Secondary, cx)
                    }),
                )
                .on_scroll(cx.listener(|v, _, _, cx| v.cancel_saved_card_press(cx)))
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, _, cx| {
                    if !v.saved_section_action_key(e, cx) {
                        v.saved_section_key(None, e, cx);
                    }
                }));
            let root = match &self.desktop.as_ref().unwrap().page {
                Page::Section(_) => {
                    root.child(view::button("shelf-preview", "View All", cx, |v, cx| {
                        v.open_saved_section("movie".into(), cx)
                    }))
                }
                Page::LibraryExtras(library::Screen::SavedSection(s)) => {
                    root.child(library::saved::expanded::render_section(
                        s,
                        self.desktop.as_ref().unwrap(),
                        width,
                        height,
                        cx,
                    ))
                }
                Page::Details(..) => root.child(view::button(
                    "details-back",
                    "Details Back",
                    cx,
                    Player::back_screen,
                )),
            };
            root.relative().when_some(
                library::saved::expanded::actions::overlay(
                    self.desktop.as_ref().unwrap(),
                    width,
                    height,
                    cx,
                ),
                |r, p| r.child(p),
            )
        }
    }
    mod view {
        use super::*;
        use gpui::{ElementId, Role, SharedString, Stateful};
        pub(super) fn col() -> Div {
            div().flex().flex_col().gap(px(5.))
        }
        pub(super) fn row() -> Div {
            div().flex().flex_row().gap(px(4.))
        }
        pub(super) fn muted(label: impl Into<SharedString>) -> Div {
            div().child(label.into())
        }
        pub(super) fn button(
            id: impl Into<ElementId>,
            label: impl Into<SharedString>,
            cx: &Context<Player>,
            handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
        ) -> Stateful<Div> {
            let label = label.into();
            let key = label.to_string();
            div()
                .id(id)
                .role(Role::Button)
                .tab_index(0)
                .h(px(24.))
                .w(px(100.))
                .flex_none()
                .relative()
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| {
                            BUTTON_BOUNDS.with_borrow_mut(|m| {
                                m.insert(key.clone(), bounds);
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
    mod catalog {
        use super::*;
        pub(super) fn header(title: String, subtitle: Option<String>, cx: &Context<Player>) -> Div {
            view::row()
                .h(px(48.))
                .child(view::button("grid-back", "Back", cx, Player::back_screen))
                .child(title)
                .when_some(subtitle, |e, s| e.child(s))
        }
    }
    #[path = "library"]
    mod library {
        use super::*;
        #[derive(Clone)]
        pub(super) enum Screen {
            SavedSection(saved::expanded::SavedSection),
        }
        #[path = "saved"]
        pub(super) mod saved {
            use super::*;
            use gpui::Stateful;
            use std::collections::BTreeSet;
            #[derive(Clone, Copy, Default)]
            enum Sort {
                #[default]
                Desc,
                Asc,
            }
            impl Sort {
                fn compare(&self, a: &LibraryItem, b: &LibraryItem) -> std::cmp::Ordering {
                    match self {
                        Self::Desc => b.name.cmp(&a.name),
                        Self::Asc => a.name.cmp(&b.name),
                    }
                }
            }
            #[derive(Clone, Default)]
            pub(in crate::desktop) struct Display {
                kind: Option<String>,
                vertical: bool,
                cloud: bool,
                favorites_only: bool,
                favorites: BTreeSet<String>,
                sort: Sort,
                pub(in crate::desktop) menu: Option<()>,
                watched_titles: BTreeSet<String>,
            }
            impl Display {
                pub(in crate::desktop) fn set_watched_titles(&mut self, flags: BTreeSet<String>) {
                    self.watched_titles = flags;
                }
            }
            fn effective_kind<'a>(p: &'a Display, rows: &[LibraryItem]) -> Option<&'a str> {
                p.kind
                    .as_deref()
                    .filter(|k| rows.iter().any(|r| category(r) == *k))
            }
            fn category(i: &LibraryItem) -> String {
                i.media_category.clone().unwrap_or_else(|| i.kind.clone())
            }
            fn category_name(k: &str, _: &Desktop, _: &gpui::App) -> String {
                k.to_owned()
            }
            fn poster_with_height(
                _: &Desktop,
                i: &LibraryItem,
                grid: Option<f32>,
                art: Option<f32>,
                cx: &Context<Player>,
            ) -> Stateful<Div> {
                BUILDS.with(|n| n.set(n.get() + 1));
                let key = i.key();
                let click = (i.kind.clone(), i.id.clone());
                let keyboard = click.clone();
                let right = click.clone();
                let left_up = click.clone();
                let right_up = click.clone();
                use card_intent::Input;
                div()
                    .id(gpui::SharedString::from(key.clone()))
                    .tab_index(0)
                    .w(px(grid.unwrap_or(100.)))
                    .h(px(art.unwrap_or(140.) + 48.))
                    .flex_none()
                    .relative()
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |b, _, _, _| {
                                CARD_BOUNDS.with_borrow_mut(|m| {
                                    m.insert(key.clone(), b);
                                })
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(i.name.clone())
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                            v.saved_card_down(&click.0, &click.1, Input::Primary, e.position, cx);
                            cx.stop_propagation()
                        }),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                            v.saved_card_down(&right.0, &right.1, Input::Secondary, e.position, cx);
                            cx.stop_propagation()
                        }),
                    )
                    .on_mouse_up(
                        gpui::MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            v.saved_card_up(Some((&left_up.0, &left_up.1)), Input::Primary, cx);
                            cx.stop_propagation()
                        }),
                    )
                    .on_mouse_up(
                        gpui::MouseButton::Right,
                        cx.listener(move |v, _, _, cx| {
                            v.saved_card_up(Some((&right_up.0, &right_up.1)), Input::Secondary, cx);
                            cx.stop_propagation()
                        }),
                    )
                    .on_key_down(cx.listener(move |v, e: &KeyDownEvent, _, cx| {
                        if v.saved_section_action_key(e, cx) {
                            return;
                        }
                        if !e.is_held && e.keystroke.key == "f10" && e.keystroke.modifiers.shift {
                            v.open_saved_section_actions(
                                keyboard.0.clone(),
                                keyboard.1.clone(),
                                cx,
                            );
                            cx.stop_propagation();
                            return;
                        }
                        if v.saved_section_key(Some((&keyboard.0, &keyboard.1)), e, cx) {
                            return;
                        }
                        if !e.is_held
                            && !e.keystroke.modifiers.modified()
                            && matches!(e.keystroke.key.as_str(), "enter" | "space")
                        {
                            cx.stop_propagation();
                            v.fake_details(keyboard.0.clone(), keyboard.1.clone(), cx);
                        }
                    }))
            }
            mod action_gate;
            pub(in crate::desktop) mod card_intent;
            pub(in crate::desktop) mod expanded;
            mod expanded_overlay;
        }
    }
    #[cfg(test)]
    mod native_tests {
        use super::*;
        use gpui::{
            AppContext, HeadlessAppContext, InputEvent, KeyDownEvent, Keystroke, MouseButton,
            MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent, TouchPhase, WindowHandle,
            point, size,
        };
        fn click_at(
            app: &mut HeadlessAppContext,
            w: WindowHandle<Player>,
            at: gpui::Point<gpui::Pixels>,
        ) {
            app.update_window(w.into(), |_, win, cx| {
                win.dispatch_event(
                    MouseDownEvent {
                        button: MouseButton::Left,
                        position: at,
                        click_count: 1,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                win.dispatch_event(
                    MouseUpEvent {
                        button: MouseButton::Left,
                        position: at,
                        click_count: 1,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                win.draw(cx).clear(cx);
            })
            .unwrap();
            app.run_until_parked();
        }
        fn click(app: &mut HeadlessAppContext, w: WindowHandle<Player>, label: &str) {
            let at = BUTTON_BOUNDS
                .with_borrow(|m| m.get(label).expect("observed rendered button").center());
            click_at(app, w, at)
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
            .unwrap();
        }
        fn keyboard(app: &mut HeadlessAppContext, w: WindowHandle<Player>, key: &'static str) {
            app.update_window(w.into(), |_, win, cx| {
                win.dispatch_event(
                    KeyDownEvent {
                        keystroke: Keystroke::parse(key).unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    }
                    .to_platform_input(),
                    cx,
                );
                win.draw(cx).clear(cx);
            })
            .unwrap();
            app.run_until_parked();
        }
        fn seed() -> (HeadlessAppContext, WindowHandle<Player>, services::Data) {
            let db = Arc::new(Database::default());
            for n in 0..1000 {
                db.insert(
                    1,
                    LibraryItem {
                        kind: "movie".into(),
                        id: format!("m{n:04}"),
                        name: format!("Movie {n:04}"),
                        media_category: None,
                        ..Default::default()
                    },
                );
            }
            for n in 0..18 {
                db.insert(
                    1,
                    LibraryItem {
                        kind: "series".into(),
                        id: format!("s{n:04}"),
                        name: format!("Series {n:04}"),
                        media_category: None,
                        ..Default::default()
                    },
                );
            }
            for n in 0..40 {
                db.insert(
                    1,
                    LibraryItem {
                        kind: "anime".into(),
                        id: format!("a{n:04}"),
                        name: format!("Anime {n:04}"),
                        media_category: None,
                        ..Default::default()
                    },
                );
            }
            db.insert(
                2,
                LibraryItem {
                    kind: "movie".into(),
                    id: "sibling".into(),
                    name: "Sibling".into(),
                    media_category: None,
                    ..Default::default()
                },
            );
            let d = services::Data {
                db,
                profile: 1,
                poster: Default::default(),
                images: None,
            };
            let mut app = HeadlessAppContext::with_platform(
                gpui_platform::current_platform(true).text_system(),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            let d0 = d.clone();
            let win = app
                .open_window(size(px(1500.), px(640.)), move |_, cx| {
                    cx.new(|_| Player {
                        desktop: Some(Desktop {
                            page: Page::Section(Section::Library),
                            back: Vec::new(),
                            data: Some(d0.clone()),
                            lib: d0.library().unwrap(),
                            library_display: Default::default(),
                            loading: false,
                            artwork: Artwork,
                            notice: None,
                        }),
                        delay: false,
                        pending: Vec::new(),
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            check(&mut app, win, |_, _| {});
            (app, win, d)
        }
        #[test]
        fn native_virtual_grid_wheel_keyboard_focus_return_and_membership() {
            let (mut app, win, d) = seed();
            check(&mut app, win, |v, cx| {
                v.open_saved_section("series".into(), cx)
            });
            check(&mut app, win, |v, _| {
                assert!(matches!(v.desktop.as_ref().unwrap().page, Page::Section(_)))
            });
            BUILDS.with(|n| n.set(0));
            CARD_BOUNDS.with_borrow_mut(|m| m.clear());
            click(&mut app, win, "View All");
            let builds = BUILDS.with(|n| n.get());
            assert!(builds > 0 && builds < 200, "bounded builds={builds}");
            println!(
                "initial 1000 cards, poster builds {builds}; painted identities {}",
                CARD_BOUNDS.with_borrow(|m| m.len())
            );
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!("mouse click failed")
                };
                let owner = s
                    .card_owner(v.desktop.as_ref().unwrap(), "movie", "m0999")
                    .expect("visible first row");
                let before = d.db.snapshots.load(Ordering::Relaxed);
                assert!(owner.check_card(&d, "movie", "m0999").is_ok());
                assert_eq!(
                    d.db.snapshots.load(Ordering::Relaxed),
                    before,
                    "point read, no full snapshot"
                );
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0000")
                        .is_none()
                );
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "sibling")
                        .is_none()
                );
                assert!(
                    owner
                        .check_card(
                            &services::Data {
                                db: d.db.clone(),
                                profile: 2,
                                poster: Default::default(),
                                images: None,
                            },
                            "movie",
                            "m0999"
                        )
                        .is_err()
                );
                assert!(
                    owner
                        .check_card(
                            &services::Data {
                                db: Arc::new(Database::default()),
                                profile: 1,
                                poster: Default::default(),
                                images: None,
                            },
                            "movie",
                            "m0999"
                        )
                        .is_err()
                );
            });
            let header_x = BUTTON_BOUNDS.with_borrow(|m| m["Back"].origin.x);
            let first_x = CARD_BOUNDS.with_borrow(|m| m["movie:m0999"].origin.x);
            assert_eq!(header_x, first_x, "header/grid responsive inset alignment");
            assert_eq!(header_x, px(32.));
            let initial_focus = app
                .update_window(win.into(), |_, w, cx| w.focused(cx))
                .unwrap()
                .expect("initial one-shot focus");
            // Actual wheel event goes to the grid; no invented pagination control.
            CARD_BOUNDS.with_borrow_mut(|m| m.clear());
            BUILDS.with(|n| n.set(0));
            app.update_window(win.into(), |_, w, cx| {
                w.dispatch_event(
                    ScrollEvent {
                        position: point(px(300.), px(220.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-1300.))),
                        touch_phase: TouchPhase::Moved,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                w.draw(cx).clear(cx);
            })
            .unwrap();
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0999")
                        .is_none(),
                    "wheel leaves first row"
                );
                let any = CARD_BOUNDS.with_borrow(|m| {
                    m.keys().filter_map(|k| k.strip_prefix("movie:")).any(|id| {
                        s.card_owner(v.desktop.as_ref().unwrap(), "movie", id)
                            .is_some()
                    })
                });
                assert!(any, "later actual rows materialized");
            });
            let wheel_builds = BUILDS.with(|n| n.get());
            assert!(wheel_builds < 200);
            println!(
                "after wheel poster builds {wheel_builds}; painted identities {}",
                CARD_BOUNDS.with_borrow(|m| m.len())
            );
            let mut selected = None;
            check(&mut app, win, |v, _| {
                let a = v.desktop.as_ref().unwrap();
                let Page::LibraryExtras(library::Screen::SavedSection(section)) = &a.page else {
                    panic!()
                };
                selected = CARD_BOUNDS.with_borrow(|m| {
                    m.iter().find_map(|(k, b)| {
                        let id = k.strip_prefix("movie:")?;
                        let y = f32::from(b.center().y);
                        (y > 60. && y < 620. && section.card_owner(a, "movie", id).is_some())
                            .then(|| (id.to_owned(), *b))
                    })
                });
            });
            let (selected_id, selected_bounds) = selected.expect("measured clickable later card");
            click_at(&mut app, win, selected_bounds.center());
            check(&mut app, win, |v, _| {
                assert!(
                    matches!(&v.desktop.as_ref().unwrap().page,Page::Details(_,id) if id==&selected_id)
                )
            });
            click(&mut app, win, "Details Back");
            check(&mut app, win, |v, _| {
                let a = v.desktop.as_ref().unwrap();
                let Page::LibraryExtras(library::Screen::SavedSection(section)) = &a.page else {
                    panic!()
                };
                assert!(section.card_owner(a, "movie", &selected_id).is_some());
            });
            let after = CARD_BOUNDS.with_borrow(|m| {
                *m.get(&format!("movie:{selected_id}"))
                    .expect("repainted wheel-selected cell")
            });
            assert_eq!(
                selected_bounds, after,
                "pointer Details return keeps observed scroll geometry"
            );
            println!("wheel pointer activation {selected_id}, bounds preserved");
            // Ordinary focus traversal from the current visible grid; End reaches final item.
            app.update_window(win.into(), |_, w, cx| {
                w.blur(cx);
                w.focus_next(cx);
                w.focus_next(cx);
                w.draw(cx).clear(cx);
            })
            .unwrap();
            keyboard(&mut app, win, "end");
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0000")
                        .is_some(),
                    "End scrolled to actual final row"
                );
            });
            assert_eq!(
                app.update_window(win.into(), |_, w, cx| w.focused(cx))
                    .unwrap(),
                Some(initial_focus.clone())
            );
            let prior_bounds =
                CARD_BOUNDS.with_borrow(|m| *m.get("movie:m0000").expect("painted final cell"));
            keyboard(&mut app, win, "enter");
            check(&mut app, win, |v, _| {
                assert!(
                    matches!(&v.desktop.as_ref().unwrap().page,Page::Details(k,id) if k=="movie"&&id=="m0000"),
                    "focused final card opens exactly that synthetic Details"
                )
            });
            click(&mut app, win, "Details Back");
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0000")
                        .is_some(),
                    "return retains visible final target"
                );
            });
            assert_eq!(
                app.update_window(win.into(), |_, w, cx| w.focused(cx))
                    .unwrap(),
                Some(initial_focus.clone())
            );
            let restored_bounds =
                CARD_BOUNDS.with_borrow(|m| *m.get("movie:m0000").expect("repainted final cell"));
            assert_eq!(
                prior_bounds, restored_bounds,
                "Details return preserves observed cell scroll geometry"
            );
            println!("return cell bounds unchanged: {:?}", restored_bounds);
            keyboard(&mut app, win, "enter");
            check(&mut app, win, |v, _| {
                assert!(
                    matches!(&v.desktop.as_ref().unwrap().page,Page::Details(_,id) if id=="m0000")
                )
            });
            // Headless Window::resize changes logical bounds; the platform's scale
            // callback delivers the resize, as in a native window size change.
            app.update_window(win.into(), |_, w, _| w.resize(size(px(900.), px(540.))))
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            check(&mut app, win, |v, _| {
                assert!(
                    matches!(&v.desktop.as_ref().unwrap().page,Page::Details(_,id) if id=="m0000")
                )
            });
            assert_eq!(
                app.update_window(win.into(), |_, w, _| w.viewport_size())
                    .unwrap(),
                size(px(900.), px(540.))
            );
            CARD_BOUNDS.with_borrow_mut(|m| m.clear());
            click(&mut app, win, "Details Back");
            check(&mut app, win, |v, _| {
                let a = v.desktop.as_ref().unwrap();
                let Page::LibraryExtras(library::Screen::SavedSection(s)) = &a.page else {
                    panic!()
                };
                assert!(
                    s.card_owner(a, "movie", "m0000").is_some(),
                    "target visible after resize while Details open"
                );
            });
            assert_eq!(
                app.update_window(win.into(), |_, w, cx| w.focused(cx))
                    .unwrap(),
                Some(initial_focus.clone())
            );
            let resized =
                CARD_BOUNDS.with_borrow(|m| *m.get("movie:m0000").expect("resized final card"));
            assert!(resized.origin.x >= px(24.) && resized.bottom_right().x <= px(876.));
            assert_ne!(resized.origin.x, restored_bounds.origin.x);
            assert_eq!(BUTTON_BOUNDS.with_borrow(|m| m["Back"].origin.x), px(24.));
            println!(
                "resize 1500x640 → 900x540 while Details mounted: final target visible and focused at {:?}",
                resized
            );
            keyboard(&mut app, win, "enter");
            check(&mut app, win, |v, _| {
                assert!(
                    matches!(&v.desktop.as_ref().unwrap().page,Page::Details(_,id) if id=="m0000")
                )
            });
            d.db.remove(1, "movie", "m0000");
            click(&mut app, win, "Details Back");
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0000")
                        .is_none()
                );
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0001")
                        .is_some()
                );
            });
            // A plain redraw after moving focus to Back does not re-steal it.
            app.update_window(win.into(), |_, w, cx| {
                w.blur(cx);
                w.focus_next(cx);
                w.draw(cx).clear(cx);
            })
            .unwrap();
            let chosen = app
                .update_window(win.into(), |_, w, cx| w.focused(cx))
                .unwrap();
            assert_ne!(chosen, Some(initial_focus));
            check(&mut app, win, |_, _| {});
            assert_eq!(
                app.update_window(win.into(), |_, w, cx| w.focused(cx))
                    .unwrap(),
                chosen
            );
            click(&mut app, win, "Back");
            check(&mut app, win, |v, _| {
                assert!(matches!(v.desktop.as_ref().unwrap().page, Page::Section(_)))
            });
        }
        #[test]
        fn late_refresh_callback_cannot_replace_new_route_or_session() {
            let (mut app, win, d) = seed();
            click(&mut app, win, "View All");
            check(&mut app, win, |v, cx| {
                v.delay = true;
                v.refresh_saved_section(cx);
                assert_eq!(v.pending.len(), 1);
                v.desktop
                    .as_mut()
                    .unwrap()
                    .navigate(Page::Section(Section::Library), false);
                v.open_saved_section("anime".into(), cx);
            });
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "anime", "a0039")
                        .is_some()
                );
            });
            check(&mut app, win, |v, cx| (v.pending.remove(0))(v, cx));
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "anime", "a0039")
                        .is_some(),
                    "old movie callback rejected"
                );
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "m0999")
                        .is_none()
                );
            });
            check(&mut app, win, |v, cx| {
                v.delay = true;
                v.refresh_saved_section(cx);
                d.db.remove(1, "anime", "a0039");
                v.delay = true;
                v.refresh_saved_section(cx);
                assert_eq!(v.pending.len(), 2);
                // Latest result wins; older one arrives after it.
                (v.pending.remove(1))(v, cx);
                (v.pending.remove(0))(v, cx);
            });
            check(&mut app, win, |v, _| {
                let a = v.desktop.as_ref().unwrap();
                let Page::LibraryExtras(library::Screen::SavedSection(s)) = &a.page else {
                    panic!()
                };
                assert!(s.card_owner(a, "anime", "a0038").is_some());
                assert!(
                    s.card_owner(a, "anime", "a0039").is_none(),
                    "older same-route refresh cannot restore removed item"
                );
            });
            check(&mut app, win, |v, cx| {
                v.delay = true;
                v.refresh_saved_section(cx);
                v.desktop.as_mut().unwrap().data = Some(services::Data {
                    db: d.db.clone(),
                    profile: 2,
                    poster: Default::default(),
                    images: None,
                });
                (v.pending.remove(0))(v, cx);
            });
            check(&mut app, win, |v, _| {
                let Page::LibraryExtras(library::Screen::SavedSection(s)) =
                    &v.desktop.as_ref().unwrap().page
                else {
                    panic!()
                };
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "anime", "a0039")
                        .is_none(),
                    "same route wrong profile rejected"
                );
                assert!(
                    s.card_owner(v.desktop.as_ref().unwrap(), "movie", "sibling")
                        .is_none()
                );
            });
        }
    }
}
