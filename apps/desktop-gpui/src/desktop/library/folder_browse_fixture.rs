use super::*;
use crate::services::Host;
use gpui::{HeadlessAppContext, WindowHandle, size};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn action<R>(
    app: &mut HeadlessAppContext,
    win: WindowHandle<Player>,
    f: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
) -> R {
    app.update_window(win.into(), |v, _, cx| {
        v.downcast::<Player>().ok().unwrap().update(cx, f)
    })
    .unwrap()
}

fn wait(app: &mut HeadlessAppContext, win: WindowHandle<Player>, f: impl Fn(&Desktop) -> bool) {
    let start = Instant::now();
    loop {
        app.run_until_parked();
        if action(app, win, |p, _| f(p.app())) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "Folder did not settle: {:?}",
            action(app, win, |p, _| p.app().notice.clone())
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn click(app: &mut HeadlessAppContext, win: WindowHandle<Player>, name: &str) {
    app.update_window(win.into(), |_, w, cx| {
        TMDB_FIXTURE_BOUNDS.with_borrow_mut(|seen| seen.clear());
        w.draw(cx).clear(cx);
        let point = tmdb_fixture_position(name);
        assert!(
            point.y >= px(0.) && point.y < w.viewport_size().height,
            "{name} outside viewport"
        );
        w.simulate_mouse_move(point, cx);
        w.draw(cx).clear(cx);
        w.dispatch_event(
            gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                button: gpui::MouseButton::Left,
                position: point,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        w.dispatch_event(
            gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                button: gpui::MouseButton::Left,
                position: point,
                modifiers: Default::default(),
                click_count: 1,
            }),
            cx,
        );
    })
    .unwrap()
}

#[test]
#[ignore = "requires isolated native rendering and explicit loopback addon; use verify-desktop.sh"]
fn real_desktop_collection_rows_view_all_exact_source() {
    let scratch =
        std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
    assert_eq!(
        std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from),
        Some(scratch.join("config"))
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
    let record = paths.clone();
    let done = Arc::new(AtomicBool::new(false));
    let quit = done.clone();
    struct Stop(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);
    impl Drop for Stop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
            if let Some(worker) = self.1.take() {
                let _ = worker.join();
            }
        }
    }
    let worker = std::thread::spawn(move || {
        while !quit.load(Ordering::Acquire) {
            let Ok((mut socket, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reader = BufReader::new(&socket);
            let mut request = String::new();
            if reader.read_line(&mut request).unwrap_or_default() == 0 {
                continue;
            }
            let target = request.split_whitespace().nth(1).unwrap();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or_default() == 0 || header.trim().is_empty() {
                    break;
                }
            }
            record.lock().unwrap().push(target.to_owned());
            let (status, body) = match target {
                "/manifest.json" => (
                    "200 OK",
                    r#"{"id":"fixture.folder","name":"Folder sources","version":"1.0.0","resources":["catalog","meta"],"types":["movie"],"catalogs":[{"type":"movie","id":"alpha","name":"First Shelf"},{"type":"movie","id":"beta","name":"Second Shelf","extra":[{"name":"genre","isRequired":true,"options":["Drama","Comedy"]},{"name":"skip"}]}]}"#,
                ),
                "/catalog/movie/alpha.json" => (
                    "200 OK",
                    r#"{"metas":[{"id":"tt0000001","type":"movie","name":"Only First Shelf"}]}"#,
                ),
                "/catalog/movie/beta/genre=Drama.json" => (
                    "200 OK",
                    r#"{"metas":[{"id":"tt0000002","type":"movie","name":"Visible Drama"},{"id":"tt0000099","type":"movie","name":"Future Drama","released":"2099-12-01T00:00:00Z"}]}"#,
                ),
                "/catalog/movie/beta/genre=Drama&skip=2.json" => (
                    "200 OK",
                    r#"{"metas":[{"id":"tt0000003","type":"movie","name":"More Drama"}]}"#,
                ),
                "/meta/movie/tt0000003.json" => (
                    "200 OK",
                    r#"{"meta":{"id":"tt0000003","type":"movie","name":"More Drama"}}"#,
                ),
                _ => ("404 Not Found", "{}"),
            };
            let _ = write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let _stop = Stop(done, Some(worker));
    let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let host = Host::Local(db.clone());
    let data = rt().block_on(host.select(1, "")).unwrap();
    let other = crate::services::library::test_profile_data(db, 2).unwrap();
    rt().block_on(
        data.addons()
            .install(&data.client, &format!("{origin}/manifest.json"), true),
    )
    .unwrap();
    data.set_native_home(services::settings::HomeSetting::HideUnreleased(true))
        .unwrap();
    data.set_native_home(services::settings::HomeSetting::ShowCatalogType(false))
        .unwrap();
    let initial = r#"[{"id":"collection","title":"Local Rows","viewMode":"ROWS","folders":[{"id":"folder","title":"Folder","sources":[{"provider":"addon","addonId":"fixture.folder","type":"movie","catalogId":"alpha"},{"provider":"addon","addonId":"fixture.folder","type":"movie","catalogId":"beta","genre":"Drama"}]}]}]"#;
    let key = nuvio_storage::profile_setting_key("collections_json", data.profile);
    data.db.set_setting(&key, initial).unwrap();
    assert!(other.collections().unwrap().is_empty());

    let mut app = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(crate::assets::Assets),
        gpui_platform::current_headless_renderer,
    );
    app.update(|cx| crate::assets::load_fonts(cx));
    let win = app
        .open_window(size(px(1150.), px(1000.)), move |w, cx| {
            cx.new(|cx| {
                let mut p = Player::new(w, cx);
                p.start_host(move || Ok(host), cx);
                p
            })
        })
        .unwrap();
    app.simulate_window_scale_factor_change(win.into(), 1.);
    wait(&mut app, win, |a| a.data.is_some() && !a.loading);
    action(&mut app, win, |v, cx| v.open_collections(cx));
    wait(
        &mut app,
        win,
        |a| matches!(&a.page, Page::LibraryExtras(Screen::Collections(c)) if c.len() == 1),
    );
    click(&mut app, win, "collection-0");
    click(&mut app, win, "folder-0");
    let rows = |a: &Desktop| {
        !a.loading
            && matches!(&a.page, Page::LibraryExtras(Screen::Folder(l))
        if l.rows && l.groups.len() == 2 && l.groups.iter().all(|g| g.page.is_some()))
    };
    wait(&mut app, win, rows);
    action(&mut app, win, |v, _| {
        let Page::LibraryExtras(Screen::Folder(rows)) = &v.app().page else {
            panic!("Rows route")
        };
        assert_eq!(rows.groups[0].label, "First Shelf");
        assert_eq!(rows.groups[1].label, "Second Shelf · Drama");
        let preview = rows.groups[1].page.as_ref().unwrap();
        assert_eq!(preview.items.len(), 1);
        assert_eq!(
            preview.next[0].1, 2,
            "filtered future must not change provider offset"
        );
    });
    click(&mut app, win, "expand-1");
    let expanded = |a: &Desktop, count| {
        !a.loading
            && matches!(&a.page, Page::LibraryExtras(Screen::Folder(l))
        if l.expanded && l.title == "Second Shelf · Drama" && l.groups.len() == 1
            && l.groups[0].page.as_ref().is_some_and(|p| p.items.len() == count))
    };
    wait(&mut app, win, |a| expanded(a, 1));
    assert!(paths.lock().unwrap().iter().all(|p| !p.contains("skip=")));
    click(&mut app, win, "more");
    wait(&mut app, win, |a| expanded(a, 2));
    click(&mut app, win, "item-1");
    wait(
        &mut app,
        win,
        |a| matches!(&a.page, Page::Details(m) if m.id == "tt0000003"),
    );
    action(&mut app, win, |v, cx| v.back_screen(cx));
    wait(&mut app, win, |a| expanded(a, 2));
    click(&mut app, win, "expanded-back");
    wait(&mut app, win, rows);
    click(&mut app, win, "expand-1");
    wait(&mut app, win, |a| expanded(a, 1));
    data.db
        .set_setting(&key, &initial.replace("Drama", "Comedy"))
        .unwrap();
    let before = paths.lock().unwrap().clone();
    click(&mut app, win, "more");
    wait(&mut app, win, |a| {
        !a.loading && a.notice.as_deref().is_some_and(|n| n.contains("folder changed"))
    });
    assert_eq!(*paths.lock().unwrap(), before);
    assert_eq!(
        before
            .iter()
            .filter(|p| p.contains("skip="))
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["/catalog/movie/beta/genre=Drama&skip=2.json"]
    );
    assert!(other.collections().unwrap().is_empty());
}
