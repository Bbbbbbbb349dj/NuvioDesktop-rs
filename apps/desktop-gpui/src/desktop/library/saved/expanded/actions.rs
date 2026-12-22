//! New module `saved/expanded/actions.rs`, intended to be declared from expanded.rs.
//! Requires `SavedSection.actions: Actions` initialized using Actions::new(cx).
//! See INTEGRATION.md for exact existing call sites and module declarations.
use super::super::{
    action_gate::{Action, Gate},
    card_intent::{CardIntent, Input, Intent},
    expanded_overlay::{self, Choice},
};
use super::*;
use crate::desktop::rt;
use std::time::Duration;

#[derive(Clone)]
struct Menu {
    item: Arc<LibraryItem>,
    watched: bool,
    can_watch: bool,
    can_remove: bool,
    sources: [Option<String>; 2],
    selected: usize,
}
#[derive(Clone)]
pub(super) struct Actions {
    gesture: CardIntent<CardKey>,
    gate: Gate<CardKey>,
    menu: Option<Menu>,
    focus: FocusHandle,
    focus_pending: bool,
    press_origin: Option<gpui::Point<Pixels>>,
}
impl Actions {
    pub(super) fn new(cx: &mut Context<Player>) -> Self {
        Self {
            gesture: Default::default(),
            gate: Default::default(),
            menu: None,
            focus: cx.focus_handle(),
            focus_pending: false,
            press_origin: None,
        }
    }
    pub(super) fn reset(&mut self) {
        self.gate.dismiss();
        self.menu = None;
        self.gesture.reset();
        self.focus_pending = false;
        self.press_origin = None;
    }
    pub(super) fn cancel_press(&mut self) {
        self.gesture.cancel();
        self.press_origin = None;
    }
}

fn visible_key(s: &SavedSection, kind: &str, id: &str) -> Option<CardKey> {
    s.visible_index(kind, id)
        .map(|_| (kind.to_owned(), id.to_owned()))
}

impl SavedSection {
    pub(in crate::desktop) fn reset_actions(&mut self) {
        self.actions.reset()
    }
    pub(in crate::desktop) fn set_menu_focus(
        &mut self,
        win: &mut Window,
        cx: &mut Context<Player>,
    ) -> bool {
        if self.actions.menu.is_none() {
            return false;
        }
        if std::mem::take(&mut self.actions.focus_pending) {
            self.actions.focus.focus(win, cx);
        }
        true
    }
}

impl Player {
    /// A right press matches original behavior. A primary press schedules only
    /// a timer ticket; Details is opened solely on live primary release.
    pub(in crate::desktop) fn saved_card_down(
        &mut self,
        kind: &str,
        id: &str,
        input: Input,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if a.loading {
            return;
        }
        let active = a.data.as_ref();
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut a.page else {
            return;
        };
        if s.actions.menu.is_some() || !active.is_some_and(|d| s.owner.check_binding(d).is_ok()) {
            return;
        }
        let live = visible_key(s, kind, id);
        let route = s.route.clone();
        let (intent, ticket) = s.actions.gesture.down(input, live);
        if ticket.is_some() {
            s.actions.press_origin = Some(position);
        }
        if intent == Intent::Menu {
            self.open_saved_section_actions(kind.to_owned(), id.to_owned(), cx);
            return;
        }
        let Some(ticket) = ticket else { return };
        let kind = kind.to_owned();
        let id = id.to_owned();
        // Compose long-press is platform-configured. 500ms is the proposed native
        // default, not a measured release timing; tune independently if needed.
        let timer = cx.background_executor().timer(Duration::from_millis(500));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |v, cx| {
                let a = v.app();
                if a.loading {
                    return;
                }
                let active = a.data.as_ref();
                let Page::LibraryExtras(Screen::SavedSection(s)) = &mut a.page else {
                    return;
                };
                if !s.route.same(&route)
                    || !active.is_some_and(|d| s.owner.check_binding(d).is_ok())
                {
                    return;
                }
                let live = visible_key(s, &kind, &id);
                if s.actions.gesture.hold(&ticket, live.as_ref()) == Intent::Menu {
                    v.open_saved_section_actions(kind, id, cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::desktop) fn saved_card_up(
        &mut self,
        target: Option<(&str, &str)>,
        input: Input,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        let active = a.data.as_ref();
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut a.page else {
            return;
        };
        let live = if !a.loading
            && s.actions.menu.is_none()
            && active.is_some_and(|d| s.owner.check_binding(d).is_ok())
        {
            target.and_then(|(k, i)| visible_key(s, k, i))
        } else {
            None
        };
        let result = s.actions.gesture.up(input, live.as_ref());
        if input == Input::Primary {
            s.actions.press_origin = None;
        }
        if result == Intent::Details
            && let Some((kind, id)) = live
        {
            self.open_details(kind, id, cx);
        }
        cx.notify();
    }
    pub(in crate::desktop) fn move_saved_card_press(
        &mut self,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut self.app().page else {
            return;
        };
        if let Some(origin) = s.actions.press_origin {
            let dx = f32::from(position.x - origin.x);
            let dy = f32::from(position.y - origin.y);
            if dx * dx + dy * dy > 36. {
                s.actions.cancel_press();
                cx.notify();
            }
        }
    }
    pub(in crate::desktop) fn cancel_saved_card_press(&mut self, cx: &mut Context<Self>) {
        if let Page::LibraryExtras(Screen::SavedSection(s)) = &mut self.app().page
            && s.actions.press_origin.is_some()
        {
            s.actions.cancel_press();
            cx.notify()
        }
    }
    pub(in crate::desktop) fn saved_section_menu_open(&mut self) -> bool {
        matches!(&self.app().page, Page::LibraryExtras(Screen::SavedSection(s)) if s.actions.menu.is_some())
    }

    /// Called only from explicit right/hold/Shift+F10. This read is independent
    /// of the global loading job to avoid unmounting a card with a held button.
    pub(in crate::desktop) fn open_saved_section_actions(
        &mut self,
        kind: String,
        id: String,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        if a.loading {
            return;
        }
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut a.page else {
            return;
        };
        if s.actions.menu.is_some() || s.owner.check_binding(&d).is_err() {
            return;
        }
        let Some(idx) = s.visible_index(&kind, &id) else {
            return;
        };
        let displayed = s.rows[idx].clone();
        let Some(ticket) = s.actions.gate.begin(Some((kind.clone(), id.clone()))) else {
            return;
        };
        let owner = s.owner.clone();
        let route = s.route.clone();
        let rows = s.rows.clone();
        let handle = rt().spawn(async move {
            owner.check_card(&d, &kind, &id)?;
            if !crate::services::saved_movie_watch::is_local_saved_target(&displayed) {
                return Err("This local Saved action is unavailable.".to_owned());
            }
            let (sources, watched_raw) =
                d.db.saved_action_snapshot(d.profile, &displayed)
                    .map_err(|e| e.to_string())?
                    .ok_or("Saved item changed.")?;
            let (can_remove, local_progress) = d.db.saved_local_sources(&sources);
            let watched =
                crate::services::saved_movie_watch::checked_local_watched(watched_raw.as_deref());
            let can_watch = displayed.kind == "movie" && local_progress && watched.is_some();
            let shown = watched.is_some_and(|w| w.is_poster_watched(&kind, &id));
            if !can_remove && !can_watch {
                return Err("No verified local Saved action is available.".to_owned());
            }
            Ok::<_, String>((Arc::new(displayed), shown, can_watch, can_remove, sources))
        });
        cx.spawn(async move |this, cx| {
            let out = handle.await;
            let _ = this.update(cx, |v, cx| {
                let a = v.app();
                let active = a.data.as_ref();
                let Page::LibraryExtras(Screen::SavedSection(s)) = &mut a.page else {
                    return;
                };
                if a.loading
                    || !s.route.same(&route)
                    || !Arc::ptr_eq(&s.rows, &rows)
                    || !active.is_some_and(|d| s.owner.check_binding(d).is_ok())
                {
                    return;
                }
                if let Ok(Ok((item, watched, can_watch, can_remove, sources))) = out {
                    let live = visible_key(s, &item.kind, &item.id);
                    if s.actions
                        .gate
                        .complete(&ticket, live.as_ref(), true, watched)
                    {
                        s.note_activation(&item.kind, &item.id);
                        s.focus_pending = false;
                        s.actions.menu = Some(Menu {
                            item,
                            watched,
                            can_watch,
                            can_remove,
                            sources,
                            selected: usize::from(!can_remove),
                        });
                        s.actions.focus_pending = true;
                        cx.notify();
                    }
                } else if s.actions.gate.cancel_pending(&ticket) {
                    a.notice = Some("This Saved action is no longer available.".into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Escape/back/menu dismissal must run before underlying grid navigation.
    #[cfg(test)]
    #[allow(
        dead_code,
        reason = "Used by the standalone offscreen integration test target, not every binary unit-test target"
    )]
    pub(crate) fn saved_action_debug_state(&mut self) -> Option<(bool, bool, bool)> {
        let Page::LibraryExtras(Screen::SavedSection(s)) = &self.app().page else {
            return None;
        };
        Some((
            s.actions.menu.is_some(),
            s.actions.gesture.awaiting_release(),
            s.actions.menu.as_ref().is_some_and(|m| m.can_watch),
        ))
    }
    pub(in crate::desktop) fn dismiss_saved_section_actions(
        &mut self,
        cx: &mut Context<Self>,
    ) -> bool {
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut self.app().page else {
            return false;
        };
        let had = s.actions.gate.dismiss();
        s.actions.menu = None;
        s.actions.focus_pending = false;
        if had {
            s.focus_pending = true;
            cx.notify();
        }
        had
    }

    pub(in crate::desktop) fn choose_saved_section_action(
        &mut self,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if a.loading {
            return;
        };
        let Some(d) = a.data.clone() else { return };
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut a.page else {
            return;
        };
        if s.owner.check_binding(&d).is_err() || s.actions.gesture.awaiting_release() {
            return;
        }
        let Some(menu) = s.actions.menu.as_mut() else {
            return;
        };
        let action = match choice {
            Choice::Remove if menu.can_remove => Action::Remove,
            Choice::Watched(w) if menu.can_watch => Action::SetWatched(w),
            _ => return,
        };
        let item = menu.item.clone();
        let watched = menu.watched;
        let sources = menu.sources.clone();
        let live = visible_key(s, &item.kind, &item.id);
        if s.actions.gate.take(action, live.as_ref()).is_none() {
            return;
        }
        let owner = s.owner.clone();
        let route = s.route.clone();
        s.actions.menu = None;
        s.actions.focus_pending = false;
        self.job(async move {
            owner.check_card(&d,&item.kind,&item.id)?;
            if !crate::services::saved_movie_watch::is_local_saved_target(&item){return Err("This local Saved action is unavailable.".into())}
            match action {
                Action::Remove=>if !d.db.remove_saved_item_if_current(d.profile,&item,&sources).map_err(|e|e.to_string())?{return Err("Saved title changed. Reopen its options.".into())},
                Action::SetWatched(desired)=>d.set_saved_movie_watched(&item,&sources,watched,desired)?,
            }
            let items=d.library()?;let flags=d.library_watch_flags(&items)?;Ok((items,flags))
        },cx,move |v,(items,flags),cx| {
            let a=v.app();if !matches!(&a.page,Page::LibraryExtras(Screen::SavedSection(s)) if s.route.same(&route)){return}
            a.lib=items;a.library_display.set_watched_titles(flags);v.refresh_saved_section(cx);
        });
    }

    pub(in crate::desktop) fn saved_section_action_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.key == "escape" && self.dismiss_saved_section_actions(cx) {
            cx.stop_propagation();
            return true;
        }
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut self.app().page else {
            return false;
        };
        let Some(menu) = s.actions.menu.as_mut() else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        let choice = match key {
            "up" | "down" | "tab" => {
                if menu.can_watch && menu.can_remove {
                    menu.selected = 1 - menu.selected;
                }
                cx.notify();
                None
            }
            "enter" | "space" if !event.is_held && !event.keystroke.modifiers.modified() => {
                Some(if menu.selected == 0 {
                    Choice::Remove
                } else {
                    Choice::Watched(!menu.watched)
                })
            }
            _ => None,
        };
        if let Some(choice) = choice {
            self.choose_saved_section_action(choice, cx)
        }
        cx.stop_propagation();
        true
    }
}

pub(in crate::desktop) fn overlay(
    a: &Desktop,
    width: f32,
    height: f32,
    cx: &Context<Player>,
) -> Option<gpui::Stateful<Div>> {
    let Page::LibraryExtras(Screen::SavedSection(s)) = &a.page else {
        return None;
    };
    if !s.bound(a) || a.loading {
        return None;
    }
    let menu = s.actions.menu.as_ref()?;
    let layout = s.layout.get();
    Some(expanded_overlay::render(
        a,
        expanded_overlay::OverlayState {
            item: &menu.item,
            watched: menu.watched,
            can_watch: menu.can_watch,
            can_remove: menu.can_remove,
            enabled: !s.actions.gesture.awaiting_release(),
            selected: menu.selected,
            focus: &s.actions.focus,
        },
        width,
        height,
        layout.cell / layout.artwork.max(1.),
        cx,
    ))
}
