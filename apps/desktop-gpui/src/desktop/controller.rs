//! An opt-in bridge to the existing native gamepad pollers. Workers only enqueue native
//! commands for this main window; they do not simulate OS keyboard events or grab devices.
use super::{
    spatial::{ControllerInput, Direction},
    *,
};
use nuvio_controller::{
    ControllerDirection as Axis, ControllerEvent, ControllerInputHandle, ControllerMessage, XboxButton,
};
use std::sync::{
    Weak,
    atomic::{AtomicU64, Ordering},
};

pub(super) const SUPPORTED: bool = cfg!(any(target_os = "linux", windows));

#[derive(Clone, Default)]
struct Foreground(Arc<AtomicU64>);
impl Foreground {
    // Low bit is active; remaining bits identify activation epochs. Queued work from a
    // prior focus epoch is rejected even if the user switches away and back before delivery.
    fn change(&self, active: bool) {
        let mut state = self.0.load(Ordering::Acquire);
        while (state & 1 == 1) != active {
            match self.0.compare_exchange_weak(
                state,
                state.wrapping_add(1),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(current) => state = current,
            }
        }
    }
    fn ticket(&self) -> Option<u64> {
        let state = self.0.load(Ordering::Acquire);
        (state & 1 == 1).then_some(state)
    }
}
#[derive(Clone)]
pub(super) struct Ticket(Foreground, u64, Instant);
impl Ticket {
    pub(super) fn current(&self, v: &Player, window: &Window) -> bool {
        window.is_window_active()
            && self.2.elapsed() <= Duration::from_millis(300)
            && self.0.ticket() == Some(self.1)
            && v.desktop.as_ref().is_some_and(|a| {
                a.controller
                    .as_ref()
                    .zip(a.data.as_ref())
                    .is_some_and(|(worker, d)| {
                        d.controller_enabled
                            && d.profile == worker.profile
                            && worker.owner.ptr_eq(&Arc::downgrade(&d.db))
                            && Arc::ptr_eq(&worker.foreground.0, &self.0.0)
                            && worker.window == window.window_handle().window_id()
                    })
            })
    }
}

pub(super) struct Transport {
    /// Invalidated before detaching the queue or stopping the native poller.
    foreground: Foreground,
    owner: Weak<nuvio_storage::Database>,
    profile: i32,
    window: gpui::WindowId,
    _activation: gpui::Subscription,
    _pump: gpui::Task<()>,
    _worker: ControllerInputHandle,
}
impl Drop for Transport {
    fn drop(&mut self) {
        self.foreground.change(false);
    }
}

fn direction(axis: Axis) -> Direction {
    match axis {
        Axis::Up => Direction::Up,
        Axis::Down => Direction::Down,
        Axis::Left => Direction::Left,
        Axis::Right => Direction::Right,
    }
}
fn shell_input(event: &ControllerEvent) -> Option<ControllerInput> {
    Some(match event {
        ControllerEvent::Navigate { direction: axis, .. } => ControllerInput::Navigate(direction(*axis)),
        ControllerEvent::ButtonPressed {
            button: XboxButton::A,
        } => ControllerInput::Accept,
        ControllerEvent::ButtonPressed {
            button: XboxButton::B,
        } => ControllerInput::Back,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PlayerAction {
    Key(&'static str, bool),
    Volume(f64),
    Episodes,
    Sources,
}
fn player_action(event: &ControllerEvent) -> Option<PlayerAction> {
    use PlayerAction::*;
    Some(match event {
        ControllerEvent::Navigate {
            direction: Axis::Up, ..
        } => Volume(5.),
        ControllerEvent::Navigate {
            direction: Axis::Down,
            ..
        } => Volume(-5.),
        ControllerEvent::Navigate {
            direction: axis,
            is_repeat,
        } => Key(direction(*axis).key(), *is_repeat),
        ControllerEvent::ButtonPressed { button } => match button {
            XboxButton::A => Key("space", false),
            XboxButton::B => Key("escape", false),
            XboxButton::X => Key("a", false),
            XboxButton::Y => Key("s", false),
            XboxButton::LB | XboxButton::LT => Key("left", false),
            XboxButton::RB | XboxButton::RT => Key("right", false),
            XboxButton::Menu => Episodes,
            XboxButton::View => Sources,
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn sync(v: &mut Player, window: &mut Window, cx: &mut Context<Player>) {
    // Offscreen tests inject normalized input via the normal renderer path; never open
    // host input devices as a side effect of validating isolated test preferences.
    if !SUPPORTED || cfg!(test) {
        return;
    }
    let Some(a) = v.desktop.as_mut() else { return };
    let Some(d) = a.data.as_ref().filter(|d| d.controller_enabled) else {
        a.controller = None;
        return;
    };
    let wid = window.window_handle().window_id();
    let owner = Arc::downgrade(&d.db);
    let profile = d.profile;
    if a.controller.as_ref().is_some_and(|running| {
        running.profile == profile && running.owner.ptr_eq(&owner) && running.window == wid
    }) {
        return;
    }
    a.controller = None;
    let foreground = Foreground::default();
    foreground.change(window.is_window_active());
    let observe = foreground.clone();
    let activation =
        cx.observe_window_activation(window, move |_, w, _| observe.change(w.is_window_active()));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(Ticket, ControllerEvent)>(24);
    let push = foreground.clone();
    let polling = foreground.clone();
    let worker = nuvio_controller::start_controller_input(
        move |message, epoch| {
            if let ControllerMessage::Event(
                event @ (ControllerEvent::Navigate { .. } | ControllerEvent::ButtonPressed { .. }),
            ) = message
                && let Some(n) = epoch.filter(|n| Some(*n) == push.ticket())
            {
                let _ = tx.try_send((Ticket(push.clone(), n, Instant::now()), event));
            }
        },
        move || polling.ticket(),
        true,
    );
    let pump = cx.spawn_in(window, async move |view, ctx| {
        while let Some((ticket, event)) = rx.recv().await {
            if view
                .update_in(ctx, |v, w, cx| handle(v, event, ticket, w, cx))
                .is_err()
            {
                break;
            }
        }
    });
    a.controller = Some(Transport {
        foreground,
        profile,
        owner,
        window: wid,
        _activation: activation,
        _pump: pump,
        _worker: worker,
    });
}

fn handle(
    v: &mut Player,
    event: ControllerEvent,
    ticket: Ticket,
    window: &mut Window,
    cx: &mut Context<Player>,
) {
    if !ticket.current(v, window) {
        return;
    }
    if v.commands.is_none() {
        if let Some(input) = shell_input(&event) {
            v.controller_input_gated(input, Some(ticket), window, cx);
        }
        return;
    }
    let Some(action) = player_action(&event) else {
        return;
    };
    match action {
        PlayerAction::Key(key, held) => v.key(
            &KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).expect("fixed controller mapping"),
                is_held: held,
                prefer_character_input: false,
            },
            window,
            cx,
        ),
        _ if v.output.error.is_some()
            || v.pip_locked
            || v.still_watching_open()
            || v.playback_panel_open()
            || v.panel.is_some() => {}
        PlayerAction::Volume(delta) => v.send(crate::Command::AdjustVolume(delta)),
        PlayerAction::Episodes => v.show_playback_episodes(),
        PlayerAction::Sources => v.show_playback_sources(),
    }
    cx.notify();
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn inject_shell_event(
    v: &mut Player,
    event: ControllerEvent,
    w: &mut Window,
    cx: &mut Context<Player>,
) -> bool {
    shell_input(&event).is_some_and(|input| v.controller_input(input, w, cx))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_opt_in_is_default_off_and_profile_scoped() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = services::library::test_profile_data(db.clone(), 1).unwrap();
        let other = services::library::test_profile_data(db.clone(), 2).unwrap();
        assert!(!a.controller_enabled && !other.controller_enabled);
        assert!(a.set_controller_enabled(true).unwrap());
        assert!(
            services::library::test_profile_data(db.clone(), 1)
                .unwrap()
                .controller_enabled
        );
        assert!(
            !services::library::test_profile_data(db.clone(), 2)
                .unwrap()
                .controller_enabled
        );
        a.set_controller_enabled(false).unwrap();
        assert!(
            !services::library::test_profile_data(db, 1)
                .unwrap()
                .controller_enabled
        );
    }

    #[test]
    fn old_or_inactive_foreground_epochs_are_invalidated() {
        let gate = Foreground::default();
        assert_eq!(gate.ticket(), None);
        gate.change(true);
        let first = gate.ticket().unwrap();
        gate.change(true);
        assert_eq!(gate.ticket(), Some(first));
        gate.change(false);
        assert_eq!(gate.ticket(), None);
        gate.change(true);
        assert_ne!(gate.ticket(), Some(first));
    }
    #[test]
    fn shell_and_player_map_the_same_buttons_to_distinct_actions() {
        let a = ControllerEvent::ButtonPressed {
            button: XboxButton::A,
        };
        assert!(matches!(shell_input(&a), Some(ControllerInput::Accept)));
        assert_eq!(player_action(&a), Some(PlayerAction::Key("space", false)));
        let released = ControllerEvent::ButtonReleased {
            button: XboxButton::A,
        };
        assert!(shell_input(&released).is_none());
        assert_eq!(player_action(&released), None);
        let up = ControllerEvent::Navigate {
            direction: Axis::Up,
            is_repeat: true,
        };
        assert!(matches!(
            shell_input(&up),
            Some(ControllerInput::Navigate(Direction::Up))
        ));
        assert_eq!(player_action(&up), Some(PlayerAction::Volume(5.)));
    }
}
