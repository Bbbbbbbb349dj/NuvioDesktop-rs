//! An in-player view of the existing room, never a parallel party session.
use super::{Action, chat_label, col, muted, row, visible};
use crate::Player;
use crate::desktop::{Field, Fields, view::input};
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px, rgb, rgba,
};

#[derive(PartialEq, Eq)]
struct RoomPin {
    room: String,
    member: String,
}
impl RoomPin {
    fn from_room(room: &nuvio_party::ActiveParty) -> Self {
        Self {
            room: room.id.clone(),
            member: room.member_id.clone(),
        }
    }

    fn matches(&self, room: &nuvio_party::ActiveParty) -> bool {
        self.room == room.id && self.member == room.member_id
    }
}

pub(crate) struct PlaybackDock {
    open: Option<RoomPin>,
    pill: FocusHandle,
    close: FocusHandle,
    copy: FocusHandle,
    chat_button: FocusHandle,
    send: FocusHandle,
    chat: bool,
}
impl PlaybackDock {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            open: None,
            pill: cx.focus_handle().tab_index(0).tab_stop(true),
            close: cx.focus_handle().tab_index(0).tab_stop(true),
            copy: cx.focus_handle().tab_index(0).tab_stop(true),
            chat_button: cx.focus_handle().tab_index(0).tab_stop(true),
            send: cx.focus_handle().tab_index(0).tab_stop(true),
            chat: false,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.open = None;
        self.chat = false;
    }

    pub(super) fn observe(&mut self, next: &crate::services::party::View) -> bool {
        if self
            .open
            .as_ref()
            .is_some_and(|pin| next.unavailable || next.room.as_ref().is_none_or(|room| !pin.matches(room)))
        {
            self.reset();
            return true;
        }
        false
    }
}

const MESSAGE: Field = Field::PlaybackPartyMessage;

pub(super) fn clear_draft(fields: &mut Fields) {
    fields.playback_party_message.clear();
    blur_draft(fields);
}

fn blur_draft(fields: &mut Fields) {
    if fields.focus == Some(MESSAGE) {
        fields.focus = None;
        fields.pending_focus.set(false);
        fields.marked = None;
        *fields.layout.borrow_mut() = None;
    }
}

fn pill_top(width: f32) -> f32 {
    // Exact desktop 0.1.44-beta controls.css breakpoints: slider-bottom - 2.
    if width >= 1440. {
        26.
    } else if width >= 1024. {
        22.
    } else if width >= 768. {
        18.
    } else {
        14.
    }
}
fn panel_left_width(width: f32) -> (f32, f32) {
    let pane = 420_f32.min((width - 24.).max(0.));
    (width - pane, pane)
}

impl Player {
    fn dock_room(&self) -> Option<&nuvio_party::ActiveParty> {
        if self.commands.is_none()
            || self.output.error.is_some()
            || self.pip.is_some()
            || self.opening_pip
            || self.pip_locked
            || self.panel.is_some()
            || self.playback_panel_open()
            || self.still_watching_open()
        {
            return None;
        }
        let dock = &self.desktop.as_ref()?.party;
        dock.session.as_ref()?;
        (!dock.view.unavailable)
            .then_some(dock.view.room.as_ref())
            .flatten()
    }

    pub(crate) fn party_dock_open(&self) -> bool {
        self.playback_dock
            .open
            .as_ref()
            .zip(self.dock_room())
            .is_some_and(|(pin, room)| pin.matches(room))
    }

    pub(super) fn party_dock_chat_open(&self) -> bool {
        self.party_dock_open() && self.playback_dock.chat
    }

    pub(crate) fn reset_playback_dock(&mut self) {
        self.playback_dock.reset();
        if let Some(a) = self.desktop.as_mut() {
            clear_draft(&mut a.fields);
        }
    }

    fn composer_handle(&self) -> Option<FocusHandle> {
        self.desktop.as_ref()?.input_handles.as_ref()?.handle(MESSAGE)
    }

    fn focus_dock_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.composer_handle() {
            self.app().fields.focus_on(MESSAGE);
            handle.focus(window, cx);
        }
    }

    fn toggle_party_dock_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.party_dock_open() {
            self.playback_dock.chat = !self.playback_dock.chat;
            if self.playback_dock.chat {
                self.focus_dock_composer(window, cx);
                self.acknowledge_party_chat();
            } else {
                blur_draft(&mut self.app().fields);
                self.playback_dock.chat_button.focus(window, cx);
            }
            self.interact(cx);
        }
    }

    fn submit_dock_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.party_dock_chat_open() {
            return;
        }
        let Some(room) = self.dock_room().filter(|room| room.connected) else {
            return;
        };
        let (room, member) = (room.id.clone(), room.member_id.clone());
        let Some(app) = &self.desktop else { return };
        let text = app.fields.playback_party_message.trim();
        if app.fields.marked.is_some()
            || text.is_empty()
            || text.chars().count() > nuvio_party::PARTY_CHAT_MAX_LENGTH
        {
            return;
        }
        let body = text.to_owned();
        if self.party_action(Action::SendTo { room, member, body }, cx) {
            clear_draft(&mut self.app().fields);
            self.focus_dock_composer(window, cx);
            self.interact(cx);
        }
    }

    fn show_party_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(room) = self.dock_room().filter(|room| !room.members.is_empty()) else {
            return;
        };
        if window.window_handle().window_id() != self.main_window.window_id() {
            return;
        }
        self.playback_dock.open = Some(RoomPin::from_room(room));
        self.scrub_ms = None;
        self.volume_drag = None;
        self.cancel_hold_speed();
        self.playback_dock.close.focus(window, cx);
        self.interact(cx);
    }

    fn close_party_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_playback_dock();
        if self.dock_room().is_some() {
            self.playback_dock.pill.focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        self.interact(cx);
    }

    pub(crate) fn party_dock_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        if window.window_handle().window_id() != self.main_window.window_id() {
            return false;
        }
        let composer = self.composer_handle();
        let composing = composer.as_ref().is_some_and(|handle| handle.is_focused(window));
        if composing && !self.party_dock_chat_open() {
            blur_draft(&mut self.app().fields);
            self.focus.focus(window, cx);
            cx.stop_propagation();
            return true;
        }
        if self.party_dock_open() {
            if composing && !matches!(key, "escape" | "tab") {
                if self.app().fields.command(
                    MESSAGE,
                    key,
                    modifiers.shift,
                    modifiers.platform || modifiers.control,
                    cx,
                ) {
                    cx.stop_propagation();
                    cx.notify();
                } else if key == "enter" {
                    // Let the OS finish marked IME composition; it must not submit.
                    if self.app().fields.marked.is_none() {
                        if !event.is_held && !modifiers.modified() {
                            self.submit_dock_message(window, cx);
                        }
                        cx.stop_propagation();
                    }
                } else if key != "space"
                    && event.keystroke.key_char.is_none()
                    && !event.prefer_character_input
                {
                    cx.stop_propagation();
                }
                // Do not call stop_propagation for printable input. GPUI must
                // still deliver it (including Space) to EntityInputHandler.
                // Returning true here prevents every player shortcut.
                return true;
            }
            // Modal focus is local; neither key repeats nor shortcuts act on
            // underlying playback while room controls have focus.
            if !event.is_held && !modifiers.alt && !modifiers.control && !modifiers.platform {
                match key {
                    "escape" => self.close_party_dock(window, cx),
                    "tab" => {
                        let connected = self.dock_room().is_some_and(|room| room.connected);
                        let dock = &self.playback_dock;
                        let copy = !dock.chat && connected;
                        let send = dock.chat
                            && connected
                            && self.desktop.as_ref().is_some_and(|a| {
                                !a.party.view.busy && !a.fields.playback_party_message.trim().is_empty()
                            });
                        let cycle = [
                            Some(&dock.close),
                            Some(&dock.chat_button),
                            copy.then_some(&dock.copy),
                            composer.as_ref().filter(|_| dock.chat),
                            send.then_some(&dock.send),
                        ];
                        let order = cycle.into_iter().flatten().collect::<Vec<_>>();
                        let at = order.iter().position(|f| f.is_focused(window)).unwrap_or(0);
                        let next = if modifiers.shift {
                            (at + order.len() - 1) % order.len()
                        } else {
                            (at + 1) % order.len()
                        };
                        let target: FocusHandle = order[next].clone();
                        if composer.as_ref() == Some(&target) {
                            self.focus_dock_composer(window, cx);
                        } else {
                            blur_draft(&mut self.app().fields);
                            target.focus(window, cx);
                        }
                        cx.notify();
                    }
                    "enter" | "space" if self.playback_dock.chat_button.is_focused(window) => {
                        self.toggle_party_dock_chat(window, cx)
                    }
                    "enter" | "space" if self.playback_dock.send.is_focused(window) => {
                        self.submit_dock_message(window, cx)
                    }
                    "enter" | "space" if self.playback_dock.copy.is_focused(window) => {
                        self.copy_from_party_dock(cx)
                    }
                    "enter" | "space" if self.playback_dock.close.is_focused(window) => {
                        self.close_party_dock(window, cx)
                    }
                    _ => {}
                }
            }
            cx.stop_propagation();
            return true;
        }
        if event.is_held
            || modifiers.alt
            || modifiers.control
            || modifiers.platform
            || self.dock_room().is_none_or(|room| room.members.is_empty())
        {
            return false;
        }
        if key == "tab" && !self.playback_dock.pill.is_focused(window) {
            self.playback_dock.pill.focus(window, cx);
            self.interact(cx);
        } else if matches!(key, "enter" | "space") && self.playback_dock.pill.is_focused(window) {
            self.show_party_dock(window, cx);
        } else {
            return false;
        }
        cx.stop_propagation();
        true
    }

    fn copy_from_party_dock(&mut self, cx: &mut Context<Self>) {
        if self.party_dock_open() && self.dock_room().is_some_and(|room| room.connected) {
            self.copy_party_link(cx);
        }
    }

    pub(crate) fn party_pill(&self, width: f32, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let room = self.dock_room()?;
        if room.members.is_empty() || self.party_dock_open() {
            return None;
        }
        let count = room.members.len();
        let size = 28.;
        let step = size * 0.7;
        let slots = count.min(4);
        let width_used = size + step * (slots - 1) as f32 + 12.;
        let pill = div()
            .id("player-party-pill")
            .absolute()
            .top(px(pill_top(width)))
            .left(px((width - width_used) / 2.))
            .w(px(width_used))
            .h(px(size + 12.))
            .rounded_full()
            .role(Role::Button)
            .aria_label("Watch party")
            .track_focus(&self.playback_dock.pill)
            .bg(rgba(0x00000000))
            .hover(|style| style.bg(rgba(0x272730d9)))
            .focus_visible(|style| style.border_1().border_color(rgb(0x9ecaff)))
            .occlude()
            .cursor_pointer()
            .on_click(cx.listener(|v, _, w, cx| v.show_party_dock(w, cx)));
        let faces = (0..slots).rev().map(|index| {
            let face = if index == 3 && count > 3 {
                format!("+{}", count - 3)
            } else {
                room.members[index]
                    .display_name
                    .trim()
                    .chars()
                    .find(|c| !c.is_control())
                    .map(|c| c.to_uppercase().collect())
                    .unwrap_or("•".into())
            };
            // No avatar URLs are rendered or fetched. These are initials of
            // participants already exposed to the authorized current room.
            div()
                .absolute()
                .left(px(6. + step * index as f32))
                .top(px(6.))
                .size(px(size))
                .rounded_full()
                .bg(rgb(0x353640))
                .border_1()
                .border_color(rgba(0x00000080))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.2))
                .font_weight(FontWeight::SEMIBOLD)
                .child(face)
        });
        let unread = self.desktop.as_ref()?.party.view.unread;
        let pill = pill.children(faces).when(unread > 0, |pill| {
            pill.aria_label(format!("Watch party, {unread} unread chat messages"))
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .min_w(px(15.))
                        .h(px(15.))
                        .px_1()
                        .rounded_full()
                        .bg(rgb(0xf5f5f5))
                        .text_color(rgb(0x15151a))
                        .text_size(px(10.))
                        .text_center()
                        .child(if unread > 99 {
                            "99+".into()
                        } else {
                            unread.to_string()
                        }),
                )
        });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let pill = pill.child(test_support::mark("pill"));
        Some(pill.into_any_element())
    }

    pub(crate) fn party_dock_overlay(&self, width: f32, cx: &Context<Self>) -> Option<Div> {
        if !self.party_dock_open() {
            return None;
        }
        let room = self.dock_room()?;
        let chat = self.playback_dock.chat;
        let view = &self.desktop.as_ref()?.party.view;
        let (left, pane_width) = panel_left_width(width);
        let close = div()
            .id("player-party-close")
            .role(Role::Button)
            .aria_label("Close")
            .track_focus(&self.playback_dock.close)
            .cursor_pointer()
            .px_3()
            .py_2()
            .rounded_full()
            .bg(rgb(0x292a30))
            .focus_visible(|style| style.border_1().border_color(rgb(0x9ecaff)))
            .child("Close")
            .on_click(cx.listener(|v, _, w, cx| v.close_party_dock(w, cx)));
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let close = close.relative().child(test_support::mark("close"));
        let label = if chat {
            "Overview".to_owned()
        } else {
            chat_label(view.unread)
        };
        let tab = div()
            .id("player-party-chat-tab")
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&self.playback_dock.chat_button)
            .cursor_pointer()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(0x292a30))
            .focus_visible(|style| style.border_1().border_color(rgb(0x9ecaff)))
            .child(label)
            .on_click(cx.listener(|v, _, w, cx| v.toggle_party_dock_chat(w, cx)));
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let tab = tab.relative().child(test_support::mark("chat"));
        let mut pane = col()
            .id("player-party-dock")
            .absolute()
            .right_0()
            .top_0()
            .h_full()
            .w(px(pane_width))
            .p_6()
            .rounded_tl(px(16.))
            .rounded_bl(px(16.))
            .bg(rgb(0x16171d))
            .occlude()
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(24.))
                            .line_height(px(32.))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child("Watch party"),
                    )
                    .child(close),
            )
            .child(muted(visible(&room.media.title, 150)))
            .child(tab)
            .when(!chat, |pane| {
                pane.child(muted(format!(
                    "Members · {}/{}",
                    room.members.len(),
                    room.max_members.max(0)
                )))
            });
        if !chat && room.connected {
            pane = pane.child(
                div()
                    .id("player-party-copy")
                    .role(Role::Button)
                    .aria_label("Copy invite link")
                    .track_focus(&self.playback_dock.copy)
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(0x292a30))
                    .focus_visible(|style| style.border_1().border_color(rgb(0x9ecaff)))
                    .child("Copy invite link")
                    .on_click(cx.listener(|v, _, _, cx| v.copy_from_party_dock(cx))),
            );
        } else if !room.connected {
            pane = pane.child(muted("Reconnecting to Watch Party…"));
        }
        let messages = div()
            .id("player-party-read-chat")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .when(view.messages.is_empty(), |d| d.child(muted("No messages yet.")))
            .children(view.messages.iter().rev().take(30).map(|message| {
                let node = col()
                    .gap_1()
                    .py_2()
                    .child(muted(if message.mine {
                        "You".into()
                    } else {
                        visible(&message.name, 40)
                    }))
                    .child(visible(&message.body, 500))
                    .when(
                        message.status == nuvio_party::PartyChatStatus::Failed,
                        |message| message.child(muted("Not sent")),
                    );
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let node = node.when(message.body == test_support::CHAT_PROOF, |node| {
                    node.relative().child(test_support::mark("peer-message"))
                });
                node
            }));
        let members = div()
            .id("player-party-roster")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .children(room.members.iter().take(40).map(|member| {
                let mut name = visible(&member.display_name, 40);
                if room.host_member_id.as_deref() == Some(member.id.as_str()) {
                    name.push_str(" · Host");
                }
                div().py_2().child(name)
            }));
        let pane = if chat {
            let deck = self.desktop.as_ref()?;
            let active = room.connected
                && !view.busy
                && deck.fields.marked.is_none()
                && !deck.fields.playback_party_message.trim().is_empty();
            let editor = input(MESSAGE, "player-party-message", "Message", deck, cx)
                .flex_1()
                .min_w_0();
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let editor = editor.relative().child(test_support::mark("composer"));
            let send = div()
                .id("player-party-send")
                .role(Role::Button)
                .aria_label("Send")
                .px_3()
                .py_2()
                .rounded_md()
                .flex_none()
                .bg(rgb(0x292a30))
                .child("Send")
                .when(active, |send| {
                    send.track_focus(&self.playback_dock.send)
                        .cursor_pointer()
                        .focus_visible(|s| s.border_1().border_color(rgb(0x9ecaff)))
                        .on_click(cx.listener(|v, _, window, cx| v.submit_dock_message(window, cx)))
                })
                .when(!active, |send| send.opacity(0.45));
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let send = send.relative().child(test_support::mark("send"));
            pane.child(messages)
                .when_some(view.error, |p, error| p.child(muted(error)))
                .child(row().gap_2().items_center().child(editor).child(send))
        } else {
            pane.child(members)
        };
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let pane = pane.child(test_support::mark("panel"));
        let backdrop = div()
            .id("dismiss-player-party-dock")
            .absolute()
            .top_0()
            .left_0()
            .w(px(left))
            .h_full()
            .occlude()
            .on_click(cx.listener(|v, _, w, cx| v.close_party_dock(w, cx)));
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(rgba(0x00000057))
                .occlude()
                .child(backdrop)
                .child(pane),
        )
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) mod test_support {
    use super::*;
    use gpui::{
        Bounds, HeadlessAppContext, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput,
        WindowHandle,
    };

    thread_local! {
        static HIT: std::cell::RefCell<std::collections::BTreeMap<&'static str, Bounds<Pixels>>> = Default::default();
    }
    pub(super) fn mark(label: &'static str) -> gpui::Canvas<()> {
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                HIT.with_borrow_mut(|m| m.insert(label, bounds));
            },
        )
        .absolute()
        .inset_0()
    }
    fn repaint(app: &mut HeadlessAppContext, w: WindowHandle<Player>) {
        HIT.with_borrow_mut(|m| m.clear());
        app.update_window(w.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
    }
    fn bounds(app: &mut HeadlessAppContext, w: WindowHandle<Player>, key: &str) -> Bounds<Pixels> {
        repaint(app, w);
        HIT.with_borrow(|seen| seen[key])
    }
    fn click(app: &mut HeadlessAppContext, w: WindowHandle<Player>, key: &str) {
        let at = bounds(app, w, key).center();
        app.update_window(w.into(), |_, win, cx| {
            win.simulate_mouse_move(at, cx);
            win.draw(cx).clear(cx);
            win.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: at,
                    click_count: 1,
                    modifiers: Default::default(),
                    first_mouse: false,
                }),
                cx,
            );
            win.dispatch_event(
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
    fn key(app: &mut HeadlessAppContext, w: WindowHandle<Player>, key: &'static str) {
        app.update_window(w.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
        })
        .unwrap();
    }

    pub(in crate::desktop::party) const CHAT_PROOF: &str = "m1 zx";

    pub(in crate::desktop::party) fn exercise_compose(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        scratch: &std::path::Path,
    ) {
        click(app, win, "pill");
        click(app, win, "chat");
        click(app, win, "composer");
        for stroke in ["m", "1", "space", "x", "left", "z"] {
            key(app, win, stroke);
        }
        super::super::tests::route(app, win, |p, _| {
            assert_eq!(p.app().fields.playback_party_message, CHAT_PROOF);
            assert!(p.output.playback.paused && (p.output.playback.position_ms - 18_000).abs() < 600);
        });
        key(app, win, "enter");
        key(app, win, "enter"); // An already-cleared draft cannot submit a second RPC.
        super::super::tests::wait(app, win, |p| {
            p.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .messages
                .iter()
                .any(|m| m.mine && m.is_sent() && m.body == CHAT_PROOF)
        });
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("party-player-composer-native.png"))
            .unwrap();
        key(app, win, "escape");
        super::super::tests::route(app, win, |p, _| {
            assert!(!p.party_dock_open() && p.output.playback.paused);
            assert!((p.output.playback.position_ms - 18_000).abs() < 600);
        });
        app.update_window(win.into(), |root, w, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, |p, _| {
                assert!(p.playback_dock.pill.is_focused(w));
            });
        })
        .unwrap();
    }

    pub(in crate::desktop::party) fn prove_peer_render(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        scratch: &std::path::Path,
    ) {
        click(app, win, "pill");
        click(app, win, "chat");
        let peer = bounds(app, win, "peer-message");
        assert!(peer.top() > px(0.) && peer.bottom() < px(576.));
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("party-player-peer-message-native.png"))
            .unwrap();
        key(app, win, "escape");
    }

    pub(in crate::desktop::party) fn type_unsent_draft(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
    ) {
        click(app, win, "pill");
        click(app, win, "chat");
        click(app, win, "composer");
        key(app, win, "z");
        super::super::tests::route(app, win, |p, _| {
            assert_eq!(p.app().fields.playback_party_message, "z")
        });
    }

    pub(in crate::desktop::party) fn exercise(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        scratch: &std::path::Path,
    ) {
        let check = |app: &mut HeadlessAppContext, expected| {
            super::super::tests::route(app, win, |p, _| {
                let room = p.dock_room().expect("same current authorized room");
                assert_eq!(
                    (room.id.as_str(), room.member_id.as_str()),
                    ("fixture-room", "fixture-follower")
                );
                assert_eq!(p.party_dock_open(), expected);
                assert!(p.output.playback.paused && p.output.frame.is_some() && p.commands.is_some());
                assert!((p.output.playback.position_ms - 18_000).abs() < 600);
            });
        };
        let pill = bounds(app, win, "pill");
        assert!((f32::from(pill.top()) - 22.).abs() <= 1.);
        assert!((f32::from(pill.center().x) - 512.).abs() <= 1.);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("party-player-pill-native.png"))
            .unwrap();
        click(app, win, "pill");
        check(app, true);
        let panel = bounds(app, win, "panel");
        assert_eq!(
            (panel.left(), panel.top(), panel.size.width, panel.size.height),
            (px(604.), px(0.), px(420.), px(576.))
        );
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("party-player-dock-native.png"))
            .unwrap();
        click(app, win, "chat");
        super::super::tests::wait(app, win, |p| {
            let party = &p.desktop.as_ref().unwrap().party;
            p.party_dock_chat_open()
                && party.view.unread == 0
                && party
                    .view
                    .messages
                    .iter()
                    .any(|m| m.body == "Synthetic unread while watching")
        });
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("party-player-chat-native.png"))
            .unwrap();
        key(app, win, "escape");
        check(app, false);
        key(app, win, "enter");
        check(app, true);
        click(app, win, "close");
        check(app, false);
    }
}
