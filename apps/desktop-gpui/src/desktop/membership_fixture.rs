use super::*;
use gpui::{HeadlessAppContext, WindowHandle, point, size};
use std::net::TcpListener;

thread_local! {
    static REFRESH: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
}
pub(super) fn refresh_marker() -> gpui::Canvas<()> {
    gpui::canvas(|_, _, _| (), |bounds, _, _, _| REFRESH.set(Some(bounds)))
        .absolute()
        .inset_0()
}
fn update<R>(
    app: &mut HeadlessAppContext,
    win: WindowHandle<Player>,
    f: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
) -> R {
    app.update_window(win.into(), |root, _, cx| {
        root.downcast::<Player>().ok().unwrap().update(cx, f)
    })
    .unwrap()
}
fn wait(app: &mut HeadlessAppContext, win: WindowHandle<Player>, f: impl Fn(&mut Player) -> bool) {
    let at = Instant::now();
    loop {
        app.run_until_parked();
        if update(app, win, |v, _| f(v)) {
            return;
        }
        assert!(
            at.elapsed() < Duration::from_secs(10),
            "Membership fixture did not settle"
        );
        std::thread::sleep(Duration::from_millis(8));
    }
}
fn draw(app: &mut HeadlessAppContext, win: WindowHandle<Player>) {
    REFRESH.set(None);
    app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
}
fn click(app: &mut HeadlessAppContext, win: WindowHandle<Player>, position: gpui::Point<gpui::Pixels>) {
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
    app.update_window(win.into(), |_, w, cx| {
        w.simulate_mouse_move(position, cx);
        w.draw(cx).clear(cx);
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                modifiers: Default::default(),
                first_mouse: false,
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                modifiers: Default::default(),
            }),
            cx,
        );
    })
    .unwrap();
}
fn scratch() -> std::path::PathBuf {
    let path =
        std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
    for (variable, name) in [("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")] {
        let expected = path.join(name);
        assert_eq!(
            std::env::var_os(variable).map(std::path::PathBuf::from),
            Some(expected.clone())
        );
        assert!(expected.symlink_metadata().unwrap().file_type().is_dir());
    }
    path
}
fn open(host: Host) -> (HeadlessAppContext, WindowHandle<Player>) {
    assert!(option_env!("NUVIO_GPUI_RELEASE_PAGE").is_none_or(str::is_empty));
    let mut app = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(crate::assets::Assets),
        gpui_platform::current_headless_renderer,
    );
    app.update(|cx| crate::assets::load_fonts(cx));
    let win = app
        .open_window(size(px(1100.), px(860.)), move |w, cx| {
            cx.new(|cx| {
                let mut v = Player::new(w, cx);
                v.start_host(move || Ok(host), cx);
                v
            })
        })
        .unwrap();
    app.simulate_window_scale_factor_change(win.into(), 1.0);
    wait(&mut app, win, |v| {
        let a = v.app();
        !a.loading && a.data.as_ref().is_some_and(|d| d.profile == 1)
    });
    update(&mut app, win, |v, cx| v.open_setting("About", cx));
    draw(&mut app, win);
    click(&mut app, win, point(px(600.), px(249.)));
    wait(
        &mut app,
        win,
        |v| matches!(&v.app().page,Page::Setting(s) if s=="Supporters & contributors"),
    );
    draw(&mut app, win);
    (app, win)
}
#[test]
#[ignore = "run tools/verify-desktop.sh with native fonts and offline fixtures"]
fn real_desktop_about_membership_local_does_not_offer_refresh() {
    let base = scratch();
    let root = base.join("membership-local");
    assert!(!root.exists());
    let (mut app, win) = open(Host::configured(&root, "", "").unwrap());
    assert!(REFRESH.get().is_none());
    app.capture_screenshot(win.into())
        .unwrap()
        .save(base.join("membership-local-no-refresh-native.png"))
        .unwrap();
}
#[test]
#[ignore = "run tools/verify-desktop.sh with native fonts and offline fixtures"]
fn real_desktop_about_membership_guest_click_never_contacts_backend() {
    let base = scratch();
    let root = base.join("membership-guest");
    assert!(!root.exists());
    let sink = TcpListener::bind("127.0.0.1:0").unwrap();
    sink.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", sink.local_addr().unwrap());
    let protection = nuvio_storage::secrets::SecretProtection::required(Some(Arc::new(
        nuvio_storage::secrets::AesGcmCipher::new(&[0x35; 32]),
    )));
    let auth = Arc::new(
        nuvio_sync::Accounts::open_with_protection(&root, &origin, "membership-local-fixture", protection)
            .unwrap(),
    );
    rt().block_on(async {
        assert!(auth.sign_in_anonymously().await.unwrap().is_anonymous);
        assert_eq!(
            auth.save_profile(nuvio_sync::ProfileDraft {
                profile_index: None,
                name: "Fixture guest".into(),
                avatar_color_hex: "#1E88E5".into(),
                avatar_id: None,
                avatar_url: None,
                profile_background_id: None,
                profile_background_url: None,
                uses_primary_addons: false,
            })
            .await
            .unwrap()
            .profiles
            .len(),
            1
        );
    });
    let (mut app, win) = open(Host::Cloud(auth));
    // The profiles' pictures are the same for everyone, and nothing else is asked for.
    let only_avatars = || loop {
        use std::io::{BufRead, BufReader, Write};
        let (mut stream, _) = match sink.accept() {
            Ok(connection) => connection,
            Err(why) => return assert_eq!(why.kind(), std::io::ErrorKind::WouldBlock),
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        assert!(
            line.starts_with("POST /rest/v1/rpc/get_avatar_catalog "),
            "{line}"
        );
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
        );
    };
    only_avatars();
    assert!(update(&mut app, win, |v, _| v.app().native_settings.membership
        == Summary::Unchecked));
    let passive = app.capture_screenshot(win.into()).unwrap();
    passive
        .save(base.join("membership-guest-passive-native.png"))
        .unwrap();
    let bounds = REFRESH.get().unwrap();
    click(
        &mut app,
        win,
        point(
            bounds.left() + bounds.size.width * 0.5,
            bounds.top() + bounds.size.height * 0.5,
        ),
    );
    wait(&mut app, win, |v| {
        v.app().native_settings.membership == Summary::SignIn
    });
    draw(&mut app, win);
    only_avatars();
    let result = app.capture_screenshot(win.into()).unwrap();
    assert!(passive.as_raw() != result.as_raw());
    result
        .save(base.join("membership-guest-refresh-sign-in-native.png"))
        .unwrap();
}
