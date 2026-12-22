use super::*;
use gpui::{Bounds, Canvas, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput};

thread_local! {
    static HIT: std::cell::RefCell<std::collections::BTreeMap<&'static str, Bounds<Pixels>>> =
        Default::default();
}

pub(in crate::desktop::party) fn mark(label: &'static str) -> Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, _, _| {
            HIT.with_borrow_mut(|hits| hits.insert(label, bounds));
        },
    )
    .absolute()
    .inset_0()
}
fn paint(app: &mut HeadlessAppContext, win: WindowHandle<Player>) {
    HIT.with_borrow_mut(|hits| hits.clear());
    app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
}
fn click(app: &mut HeadlessAppContext, win: WindowHandle<Player>, control: &str) {
    paint(app, win);
    let at = HIT.with_borrow(|hits| hits[control].center());
    app.update_window(win.into(), |_, w, cx| {
        w.simulate_mouse_move(at, cx);
        w.draw(cx).clear(cx);
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                click_count: 1,
                modifiers: Default::default(),
                first_mouse: false,
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                click_count: 1,
                modifiers: Default::default(),
            }),
            cx,
        );
    })
    .unwrap();
}
#[test]
#[ignore = "run tools/verify-desktop.sh with native fonts and offline fixtures"]
fn real_desktop_watch_party_host_removal_uses_confirmed_current_roster() {
    let scratch = std::path::PathBuf::from(
        std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"),
    );
    let (host_session, guest_session, bus, mut calls) = {
        let _rt = rt().enter();
        crate::services::party::tests::two_player_fixture()
    };
    let mut app = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(crate::assets::Assets),
        gpui_platform::current_headless_renderer,
    );
    app.update(|cx| crate::assets::load_fonts(cx));
    let mut windows = vec![];
    for session in [host_session, guest_session] {
        let win = app
            .open_window(size(px(1100.), px(860.)), |w, cx| {
                cx.new(|cx| Player::new(w, cx))
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        route(&mut app, win, |v, cx| {
            let mut a = Desktop::new();
            a.navigate(Page::Party, false);
            v.desktop = Some(a);
            v.attach_party(session, cx);
        });
        wait(&mut app, win, |v| {
            !v.desktop.as_ref().unwrap().party.view.busy
        });
        windows.push(win);
    }
    let host = windows[0];
    let guest = windows[1];
    let title = MetaDetails {
        kind: "movie".into(),
        id: "tt1".into(),
        name: "Synthetic local room".into(),
        ..Default::default()
    };
    route(&mut app, host, |v, cx| {
        assert!(v.party_action(Action::Create(Box::new(media(&title, None).unwrap())), cx))
    });
    wait(&mut app, host, |v| {
        v.desktop
            .as_ref()
            .unwrap()
            .party
            .view
            .room
            .as_ref()
            .is_some_and(|r| r.connected && r.is_host())
    });
    route(&mut app, guest, |v, cx| {
        assert!(v.party_action(Action::Preview("ABC234".into()), cx))
    });
    wait(&mut app, guest, |v| {
        let p = &v.desktop.as_ref().unwrap().party.view;
        !p.busy && p.preview_for("ABC234").is_some()
    });
    route(&mut app, guest, |v, cx| {
        assert!(v.party_action(Action::Join("ABC234".into()), cx))
    });
    wait(&mut app, guest, |v| {
        v.desktop
            .as_ref()
            .unwrap()
            .party
            .view
            .room
            .as_ref()
            .is_some_and(|r| r.connected && !r.is_host())
    });
    paint(&mut app, guest);
    assert!(!HIT.with_borrow(|hits| hits.contains_key("remove")));
    let sent = |source: &mut tokio::sync::mpsc::UnboundedReceiver<(String, serde_json::Value)>| {
        std::iter::from_fn(|| source.try_recv().ok())
            .filter(|(op, _)| op == "remove_member")
            .collect::<Vec<_>>()
    };
    // Authoritative rejection, not just hiding the button. Stale room and
    // self-removal also cannot submit an RPC even for the current host.
    for (win, room, actor, target) in [
        (guest, "fixture-room", "fixture-follower", "fixture-host"),
        (host, "stale-room", "fixture-host", "fixture-follower"),
        (host, "fixture-room", "fixture-host", "fixture-host"),
    ] {
        route(&mut app, win, |v, cx| {
            assert!(v.party_action(
                Action::RemoveMember {
                    room: room.into(),
                    host: actor.into(),
                    target: target.into(),
                },
                cx
            ))
        });
        wait(&mut app, win, |v| {
            let p = &v.desktop.as_ref().unwrap().party.view;
            !p.busy && p.error.is_some()
        });
    }
    assert!(sent(&mut calls).is_empty());
    click(&mut app, host, "remove");
    paint(&mut app, host);
    assert!(HIT.with_borrow(|hits| hits.contains_key("confirm")));
    app.capture_screenshot(host.into())
        .unwrap()
        .save(scratch.join("party-remove-member-confirmation-native.png"))
        .unwrap();
    click(&mut app, host, "cancel");
    assert!(sent(&mut calls).is_empty());
    click(&mut app, host, "remove");
    click(&mut app, host, "confirm");
    wait(&mut app, host, |v| {
        v.desktop
            .as_ref()
            .unwrap()
            .party
            .view
            .room
            .as_ref()
            .is_some_and(|r| r.is_host() && r.member(Some("fixture-follower")).is_none())
    });
    wait(&mut app, guest, |v| {
        let p = &v.desktop.as_ref().unwrap().party.view;
        p.room.is_none() && p.error == Some("You were removed from the party.")
    });
    let changes = sent(&mut calls);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        changes[0].1,
        serde_json::json!({
            "p_party_id":"fixture-room", "p_device_id":"fixture-host-device", "p_member_id":"fixture-follower"
        })
    );
    rt().block_on(async {
        let until = tokio::time::Instant::now() + Duration::from_secs(3);
        while bus.joined("fixture-follower") {
            assert!(tokio::time::Instant::now() < until);
            tokio::time::sleep(Duration::from_millis(12)).await;
        }
    });
    route(&mut app, host, |v, _| v.reset_party());
}
