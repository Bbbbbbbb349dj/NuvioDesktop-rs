use super::*;
use std::ffi::OsString;

fn launch_invite() -> nuvio_core::deep_link::AppDeepLink {
    let args = ["--open-uri", "nuvio-gpui://party/abc-234"]
        .into_iter()
        .map(OsString::from);
    let crate::launch::Launch::App(Some(link)) = crate::launch::parse(args).unwrap() else {
        panic!("Expected a native app invite, not a decodable source");
    };
    link
}
fn shell() -> HeadlessAppContext {
    let mut app = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(crate::assets::Assets),
        gpui_platform::current_headless_renderer,
    );
    app.update(|cx| crate::assets::load_fonts(cx));
    app
}
fn setup(app: &mut HeadlessAppContext, base: &std::path::Path) -> WindowHandle<Player> {
    for (var, component) in [("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")] {
        let dir = base.join(component);
        assert_eq!(
            std::env::var_os(var).map(std::path::PathBuf::from),
            Some(dir.clone())
        );
        assert!(dir.symlink_metadata().unwrap().file_type().is_dir());
    }
    let root = tempfile::tempdir_in(base).unwrap();
    // Keep the database backing this open window until the isolated test ends.
    let host = Host::configured(&root.keep(), "", "").unwrap();
    let win = app
        .open_window(size(px(1024.), px(576.)), |w, cx| {
            cx.new(|cx| Player::new(w, cx))
        })
        .unwrap();
    app.simulate_window_scale_factor_change(win.into(), 1.0);
    route(app, win, |v, cx| v.start_host(move || Ok(host), cx));
    wait(app, win, |v| {
        v.desktop
            .as_ref()
            .is_some_and(|a| a.data.is_some() && matches!(a.page, Page::Section(Section::Home)))
    });
    win
}

#[test]
#[ignore = "run tools/verify-desktop.sh with native fonts and offline fixtures"]
fn real_desktop_watch_party_invite_previews_before_explicit_join() {
    let base = std::path::PathBuf::from(
        std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"),
    );
    let mut app = shell();
    let win = setup(&mut app, &base);
    let (session, _, token, mut requests) = {
        let _rt = rt().enter();
        crate::services::party::tests::fixture()
    };
    route(&mut app, win, move |v, cx| {
        // Attach authenticated synthetic session at the seam just below
        // account authorization. Production HTTPS/account gates remain intact.
        v.attach_party(session, cx);
        v.receive_app_link(launch_invite(), cx);
    });
    wait(&mut app, win, |v| {
        v.desktop.as_ref().is_some_and(|a| {
            matches!(a.page, Page::Party)
                && !a.party.view.busy
                && a.party.view.preview_for("ABC234").is_some()
        })
    });
    let ops: Vec<_> = std::iter::from_fn(|| requests.try_recv().ok()).collect();
    assert_eq!(ops.iter().filter(|(op, _)| op == "preview").count(), 1);
    assert!(!ops.iter().any(|(op, _)| op == "join"));
    let ready = route(&mut app, win, |v, cx| {
        // A duplicate URL is idempotent while its review is already visible.
        v.receive_app_link(launch_invite(), cx);
        v.commands.is_none() && v.app().party.view.room.is_none()
    });
    assert!(ready);
    app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    app.capture_screenshot(win.into())
        .unwrap()
        .save(base.join("party-invite-preview-native.png"))
        .unwrap();
    keys(&mut app, win, &["enter"]);
    wait(&mut app, win, |v| {
        v.desktop.as_ref().is_some_and(|a| {
            a.party
                .view
                .room
                .as_ref()
                .is_some_and(|room| room.connected)
        })
    });
    let ops: Vec<_> = std::iter::from_fn(|| requests.try_recv().ok()).collect();
    assert_eq!(ops.iter().filter(|(op, _)| op == "preview").count(), 0);
    assert_eq!(ops.iter().filter(|(op, _)| op == "join").count(), 1);
    assert!(
        ops.iter()
            .any(|(op, body)| op == "join" && body["p_profile_index"] == 2)
    );
    route(&mut app, win, |v, _| v.reset_party());
    assert!(token.lock().unwrap().is_none());
}

#[test]
#[ignore = "run tools/verify-desktop.sh with native fonts and offline fixtures"]
fn real_desktop_watch_party_invite_does_not_preview_after_leaving_lobby() {
    let base = std::path::PathBuf::from(
        std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"),
    );
    let mut app = shell();
    let win = setup(&mut app, &base);
    route(&mut app, win, |v, cx| {
        // A signed-out local profile can see the code, cannot send preview.
        v.receive_app_link(launch_invite(), cx);
        let a = v.app();
        assert!(matches!(a.page, Page::Party) && a.party.invite_lookup.is_some());
        assert!(a.party.session.is_none() && a.notice.is_some());
        v.back_screen(cx);
        assert!(v.app().party.invite_lookup.is_none());
    });
    let (session, _, token, mut requests) = {
        let _rt = rt().enter();
        crate::services::party::tests::fixture()
    };
    route(&mut app, win, |v, cx| v.attach_party(session, cx));
    wait(&mut app, win, |v| {
        v.desktop.as_ref().is_some_and(|a| !a.party.view.busy)
    });
    route(&mut app, win, |v, cx| v.open_party(None, cx));
    app.run_until_parked();
    assert!(
        !std::iter::from_fn(|| requests.try_recv().ok())
            .any(|(op, _)| op == "preview" || op == "join")
    );
    route(&mut app, win, |v, _| v.reset_party());
    assert!(token.lock().unwrap().is_none());
}
