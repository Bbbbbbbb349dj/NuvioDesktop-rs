//! Hides the pointer until it moves again: while the arrows or the gamepad lead through the pages,
//! and over a picture whose controls went away.
use gpui::{App, KeyDownEvent, Keystroke, PlatformInput, Window};

/// GPUI only hides the pointer when something is typed, so this types a key that no keyboard has and
/// that writes nothing.
const KEY: &str = "nuvio-hide-pointer";

pub(crate) fn hide(window: &Window, cx: &mut App) {
    let here = window.is_window_active() && window.is_window_hovered();
    if cfg!(test) || !here || !cx.is_cursor_visible() {
        return;
    }
    window.defer(cx, |window, cx| {
        let keystroke = Keystroke {
            key: KEY.into(),
            key_char: Some(String::new()),
            ..Default::default()
        };
        let event = KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(PlatformInput::KeyDown(event), cx);
    });
}

/// The key above, which nothing may answer to.
pub(crate) fn is_hiding(event: &KeyDownEvent) -> bool {
    event.keystroke.key == KEY
}
